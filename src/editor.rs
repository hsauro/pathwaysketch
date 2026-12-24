//! A local editor: a small HTTP server on 127.0.0.1 that serves a page with the
//! script on one side and the live figure on the other.
//!
//! The page only talks to the endpoints below, so a web version can keep the
//! page and answer the same requests in the browser instead.
//!
//! Every request must carry the random token from the address the server
//! prints, and a Host header naming this machine, so other web pages cannot
//! read or save the file.

use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;

const PAGE: &str = include_str!("editor.html");
const MAX_BODY: usize = 32 << 20;

pub use crate::api::STARTER;
use crate::api::json_str;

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
                let page = PAGE
                    .replace("__TOKEN__", &self.token)
                    .replace("\"__FILE__\"", &json_str(&file))
                    .replace("\"__MODE__\"", "\"server\"");
                Response::ok("text/html; charset=utf-8", page)
            }
            ("GET", "/source") => match std::fs::read_to_string(&self.path) {
                Ok(t) => Response::ok("text/plain; charset=utf-8", t),
                Err(_) if !self.path.exists() => Response::ok("text/plain; charset=utf-8", self.initial.clone()),
                Err(e) => Response::text(500, format!("cannot read {}: {e}", self.path.display())),
            },
            ("GET", "/examples") => Response::ok("application/json", crate::api::examples_json()),
            ("POST", "/render") => Response::ok("application/json", crate::api::render_json(&body)),
            ("POST", "/export") => match crate::api::export(&body, param("fmt").unwrap_or("")) {
                Ok((bytes, kind)) => Response::ok(kind, bytes),
                Err(msg) => Response::text(422, msg),
            },
            ("POST", "/save") => match std::fs::write(&self.path, body.as_bytes()) {
                Ok(()) => Response::text(200, "saved"),
                Err(e) => Response::text(500, format!("cannot write {}: {e}", self.path.display())),
            },
            ("POST", "/import") => match crate::api::import(&body, param("name").unwrap_or("Imported.ant")) {
                Ok(script) => Response::ok("text/plain; charset=utf-8", script),
                Err(msg) => Response::text(422, msg),
            },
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
