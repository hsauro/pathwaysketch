//! A local editor: a small HTTP server on 127.0.0.1 that serves a page with the
//! script on one side and the live figure on the other.
//!
//! The page only talks to the endpoints below, so a web version can keep the
//! page and answer the same requests in the browser instead.
//!
//! Every request must carry the random token from the address the server
//! prints, and a Host header naming this machine, so other web pages cannot
//! read or save the file.

use crate::Diag;
use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};

const PAGE: &str = include_str!("editor.html");
const MAX_BODY: usize = 32 << 20;

/// Examples offered in the editor's menu.
const EXAMPLES: &[(&str, &str)] = &[
    ("Upper glycolysis", include_str!("../examples/upper_glycolysis.pds")),
    ("Glycolysis and TCA cycle", include_str!("../examples/glycolysis_tca.pds")),
    ("GAPN bypass", include_str!("../examples/gapn_bypass.pds")),
    ("Skipping reaction", include_str!("../examples/skip.pds")),
    ("Skipping reaction, straight", include_str!("../examples/skip_straight.pds")),
    ("Imported Antimony model", include_str!("../examples/glycolysis_model.pds")),
    ("MAPK cascade (signaling)", include_str!("../examples/mapk_cascade.pds")),
    ("Ras to ERK (signaling)", include_str!("../examples/ras_erk.pds")),
    ("Ultrasensitive switch (signaling)", include_str!("../examples/ultrasensitive_switch.pds")),
    ("Two-component system (signaling)", include_str!("../examples/two_component.pds")),
    ("Mitotic trigger (signaling)", include_str!("../examples/mitotic_trigger.pds")),
    ("cAMP and PKA (signaling)", include_str!("../examples/camp_pka.pds")),
];

/// The script a new file starts with.
pub const STARTER: &str = "pathway MyPathway\n  R1: A => B [ATP => ADP]\n  R2: B -> C\n  R3: C => D\n  D -| R1\nend\n";

pub struct Request {
    pub method: String,
    pub path: String,
    pub query: Vec<(String, String)>,
    pub host: String,
    pub body: Vec<u8>,
}

pub struct Response {
    pub status: u16,
    pub kind: &'static str,
    pub body: Vec<u8>,
}

impl Response {
    fn ok(kind: &'static str, body: impl Into<Vec<u8>>) -> Response {
        Response { status: 200, kind, body: body.into() }
    }
    fn text(status: u16, msg: impl Into<String>) -> Response {
        Response { status, kind: "text/plain; charset=utf-8", body: msg.into().into_bytes() }
    }
}

fn json_str(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'%' if i + 2 < b.len() => {
                let hex = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok());
                match hex {
                    Some(v) => {
                        out.push(v);
                        i += 3;
                        continue;
                    }
                    None => out.push(b'%'),
                }
            }
            b'+' => out.push(b' '),
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn random_token() -> String {
    let mut h = RandomState::new().build_hasher();
    h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos()));
    h.write_u32(std::process::id());
    let a = h.finish();
    let mut h2 = RandomState::new().build_hasher();
    h2.write_u64(a);
    format!("{:016x}{:016x}", a, h2.finish())
}

pub struct Editor {
    /// The script file that Save writes.
    pub path: PathBuf,
    pub token: String,
    /// Text served before the first save, if the file does not exist yet.
    pub initial: String,
    /// The port, for checking the Host header.
    pub port: u16,
}

impl Editor {
    pub fn new(path: PathBuf, initial: String) -> Editor {
        Editor { path, token: random_token(), initial, port: 0 }
    }

    fn render(&self, src: &str) -> Response {
        let diag_json = |errs: &[Diag]| {
            let items: Vec<String> = errs
                .iter()
                .map(|e| format!("{{\"line\":{},\"col\":{},\"msg\":{}}}", e.line, e.col, json_str(&e.msg)))
                .collect();
            format!("[{}]", items.join(","))
        };
        let body = match crate::to_svg(src) {
            Ok((svg, warnings)) => {
                let w: Vec<String> = warnings.iter().map(|w| json_str(w)).collect();
                format!("{{\"svg\":{},\"errors\":[],\"warnings\":[{}]}}", json_str(&svg), w.join(","))
            }
            Err(errs) => format!("{{\"svg\":null,\"errors\":{},\"warnings\":[]}}", diag_json(&errs)),
        };
        Response::ok("application/json", body)
    }

    fn export(&self, src: &str, fmt: &str) -> Response {
        let failed = |errs: Vec<Diag>| {
            let lines: Vec<String> = errs.iter().map(|e| e.to_string()).collect();
            Response::text(422, format!("Fix the script first:\n{}", lines.join("\n")))
        };
        match fmt {
            "svg" => match crate::to_svg(src) {
                Ok((svg, _)) => Response::ok("image/svg+xml", svg),
                Err(e) => failed(e),
            },
            "tikz" | "tex" => match crate::to_tikz(src, fmt == "tex") {
                Ok((t, _)) => Response::ok("text/plain; charset=utf-8", t),
                Err(e) => failed(e),
            },
            "ant" => match crate::to_antimony(src) {
                Ok(t) => Response::ok("text/plain; charset=utf-8", t),
                Err(e) => failed(e),
            },
            "pdf" => match crate::to_pdf(src) {
                Ok((bytes, _)) => Response::ok("application/pdf", bytes),
                Err(e) => Response::text(422, e),
            },
            _ => Response::text(400, format!("unknown format '{fmt}'")),
        }
    }

    pub fn handle(&self, req: &Request) -> Response {
        let host_ok = [format!("127.0.0.1:{}", self.port), format!("localhost:{}", self.port)].contains(&req.host);
        let token_ok = req.query.iter().any(|(k, v)| k == "t" && *v == self.token);
        if !host_ok || !token_ok {
            return Response::text(403, "This address needs the link that pathwaysketch printed when it started.");
        }
        let param = |name: &str| req.query.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str());
        let body = String::from_utf8_lossy(&req.body);
        match (req.method.as_str(), req.path.as_str()) {
            ("GET", "/") => {
                let file = self.path.display().to_string();
                let page = PAGE.replace("__TOKEN__", &self.token).replace("\"__FILE__\"", &json_str(&file));
                Response::ok("text/html; charset=utf-8", page)
            }
            ("GET", "/source") => match std::fs::read_to_string(&self.path) {
                Ok(t) => Response::ok("text/plain; charset=utf-8", t),
                Err(_) if !self.path.exists() => Response::ok("text/plain; charset=utf-8", self.initial.clone()),
                Err(e) => Response::text(500, format!("cannot read {}: {e}", self.path.display())),
            },
            ("GET", "/examples") => {
                let items: Vec<String> = EXAMPLES
                    .iter()
                    .map(|(name, text)| format!("{{\"name\":{},\"text\":{}}}", json_str(name), json_str(text)))
                    .collect();
                Response::ok("application/json", format!("[{}]", items.join(",")))
            }
            ("POST", "/render") => self.render(&body),
            ("POST", "/export") => self.export(&body, param("fmt").unwrap_or("")),
            ("POST", "/save") => match std::fs::write(&self.path, body.as_bytes()) {
                Ok(()) => Response::text(200, "saved"),
                Err(e) => Response::text(500, format!("cannot write {}: {e}", self.path.display())),
            },
            ("POST", "/import") => {
                let name = param("name").unwrap_or("Imported.ant");
                let stem = Path::new(name).file_stem().and_then(|s| s.to_str()).unwrap_or("Imported");
                let opts = crate::from_antimony::Options {
                    name: stem.to_string(),
                    source: name.to_string(),
                    ..Default::default()
                };
                match crate::antimony_to_script(&body, &opts) {
                    Ok(script) => Response::ok("text/plain; charset=utf-8", script),
                    Err(errs) => {
                        let lines: Vec<String> = errs.iter().map(|e| e.msg.clone()).collect();
                        Response::text(422, lines.join("\n"))
                    }
                }
            }
            _ => Response::text(404, "not found"),
        }
    }
}

fn read_request(stream: &mut TcpStream) -> Option<Request> {
    let mut reader = BufReader::new(stream);
    let mut first = String::new();
    reader.read_line(&mut first).ok()?;
    let mut parts = first.split_whitespace();
    let method = parts.next()?.to_string();
    let target = parts.next()?.to_string();
    let (mut length, mut host) = (0usize, String::new());
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).ok()? == 0 {
            break;
        }
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            match k.trim().to_ascii_lowercase().as_str() {
                "content-length" => length = v.trim().parse().ok()?,
                "host" => host = v.trim().to_string(),
                _ => {}
            }
        }
    }
    if length > MAX_BODY {
        return None;
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).ok()?;
    let (path, q) = target.split_once('?').unwrap_or((&target, ""));
    let query = q
        .split('&')
        .filter(|p| !p.is_empty())
        .map(|p| {
            let (k, v) = p.split_once('=').unwrap_or((p, ""));
            (percent_decode(k), percent_decode(v))
        })
        .collect();
    Some(Request { method, path: path.to_string(), query, host, body })
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        422 => "Unprocessable Content",
        _ => "Internal Server Error",
    }
}

fn open_browser(url: &str) {
    let result = if cfg!(target_os = "windows") {
        std::process::Command::new("cmd").args(["/C", "start", "", url]).spawn()
    } else if cfg!(target_os = "macos") {
        std::process::Command::new("open").arg(url).spawn()
    } else {
        std::process::Command::new("xdg-open").arg(url).spawn()
    };
    if result.is_err() {
        println!("Could not open a browser; open the address above yourself.");
    }
}

/// Serve until the process is stopped (Ctrl+C).
pub fn run(mut editor: Editor, browser: bool) -> Result<(), String> {
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| format!("cannot start the editor: {e}"))?;
    editor.port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let url = format!("http://127.0.0.1:{}/?t={}", editor.port, editor.token);
    println!("Editing {}", editor.path.display());
    println!("Open {url}");
    println!("Press Ctrl+C here to stop.");
    if browser {
        open_browser(&url);
    }
    for stream in listener.incoming() {
        let Ok(mut stream) = stream else { continue };
        let Some(req) = read_request(&mut stream) else { continue };
        let res = editor.handle(&req);
        let head = format!(
            "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
            res.status,
            reason(res.status),
            res.kind,
            res.body.len()
        );
        let _ = stream.write_all(head.as_bytes()).and_then(|_| stream.write_all(&res.body));
    }
    Ok(())
}
