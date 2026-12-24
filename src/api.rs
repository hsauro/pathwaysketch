//! What the editor page asks for, independent of how it is asked: the local
//! server (`editor`) and the WebAssembly build for the web (`wasm`) both answer
//! with these functions.

use crate::Diag;
use std::path::Path;

/// Examples offered in the editor's menu.
pub const EXAMPLES: &[(&str, &str)] = &[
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

pub fn json_str(s: &str) -> String {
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

/// The figure, errors and warnings for a script, as JSON:
/// `{"svg": "...", "errors": [{"line", "col", "msg"}], "warnings": ["..."]}`.
pub fn render_json(src: &str) -> String {
    match crate::to_svg(src) {
        Ok((svg, warnings)) => {
            let w: Vec<String> = warnings.iter().map(|w| json_str(w)).collect();
            format!("{{\"svg\":{},\"errors\":[],\"warnings\":[{}]}}", json_str(&svg), w.join(","))
        }
        Err(errs) => {
            let items: Vec<String> = errs
                .iter()
                .map(|e| format!("{{\"line\":{},\"col\":{},\"msg\":{}}}", e.line, e.col, json_str(&e.msg)))
                .collect();
            format!("{{\"svg\":null,\"errors\":[{}],\"warnings\":[]}}", items.join(","))
        }
    }
}

/// A file in the given format (svg, pdf, tikz, tex or ant) with its media type,
/// or a message saying why not.
pub fn export(src: &str, fmt: &str) -> Result<(Vec<u8>, &'static str), String> {
    let failed = |errs: Vec<Diag>| {
        let lines: Vec<String> = errs.iter().map(|e| e.to_string()).collect();
        format!("Fix the script first:\n{}", lines.join("\n"))
    };
    let text = "text/plain; charset=utf-8";
    match fmt {
        "svg" => crate::to_svg(src).map(|(s, _)| (s.into_bytes(), "image/svg+xml")).map_err(failed),
        "tikz" | "tex" => crate::to_tikz(src, fmt == "tex").map(|(t, _)| (t.into_bytes(), text)).map_err(failed),
        "ant" => crate::to_antimony(src).map(|t| (t.into_bytes(), text)).map_err(failed),
        "pdf" => crate::to_pdf(src).map(|(b, _)| (b, "application/pdf")),
        _ => Err(format!("unknown format '{fmt}'")),
    }
}

/// An Antimony model (from a file called `name`) turned into a script.
pub fn import(src: &str, name: &str) -> Result<String, String> {
    let stem = Path::new(name).file_stem().and_then(|s| s.to_str()).unwrap_or("Imported");
    let opts = crate::from_antimony::Options { name: stem.to_string(), source: name.to_string(), ..Default::default() };
    crate::antimony_to_script(src, &opts).map_err(|errs| errs.iter().map(|e| e.msg.clone()).collect::<Vec<_>>().join("\n"))
}

/// The examples as JSON: `[{"name": "...", "text": "..."}]`.
pub fn examples_json() -> String {
    let items: Vec<String> = EXAMPLES
        .iter()
        .map(|(name, text)| format!("{{\"name\":{},\"text\":{}}}", json_str(name), json_str(text)))
        .collect();
    format!("[{}]", items.join(","))
}
