//! Keeps docs/manual.md honest. A code block after `<!-- figure: NAME -->` must
//! draw without warnings, and docs/img/NAME.svg must be what it draws. A code
//! block after `<!-- error: TEXT -->` must fail with a message containing TEXT.
//! Every other block that starts with `pathway ` must at least be valid.
//!
//! Each figure is also kept as docs/img/NAME.tikz, which the LaTeX/PDF version uses.
//!
//! To redraw the figures after a change: `UPDATE_MANUAL=1 cargo test --test manual`

use std::path::Path;

struct Block {
    marker: Option<(String, String)>,
    code: String,
    line: usize,
}

fn blocks(text: &str) -> Vec<Block> {
    let lines: Vec<&str> = text.lines().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        if lines[i].starts_with("```") {
            let start = i;
            let mut code = Vec::new();
            i += 1;
            while i < lines.len() && !lines[i].starts_with("```") {
                code.push(lines[i]);
                i += 1;
            }
            // The marker, if any, is on the closest non-blank line above.
            let above = lines[..start].iter().rev().find(|l| !l.trim().is_empty()).copied().unwrap_or("");
            let marker = above
                .strip_prefix("<!-- ")
                .and_then(|m| m.strip_suffix(" -->"))
                .and_then(|m| m.split_once(": "))
                .map(|(k, v)| (k.to_string(), v.to_string()));
            out.push(Block { marker, code: code.join("\n") + "\n", line: start + 1 });
        }
        i += 1;
    }
    out
}

#[test]
fn manual_examples_are_valid_and_figures_are_current() {
    let manual = std::fs::read_to_string("docs/manual.md").unwrap();
    let update = std::env::var("UPDATE_MANUAL").is_ok();
    let mut figures = 0;
    let mut problems = Vec::new();
    for b in blocks(&manual) {
        match &b.marker {
            Some((kind, name)) if kind == "figure" => {
                figures += 1;
                let image = format!("img/{name}.svg");
                if !manual.contains(&format!("]({image})")) {
                    problems.push(format!("line {}: the figure {image} is not shown", b.line));
                }
                match pathwaysketch::to_svg(&b.code) {
                    Ok((svg, warnings)) => {
                        let tikz = pathwaysketch::to_tikz(&b.code, false).unwrap().0;
                        let tikz_path = Path::new("docs").join(format!("img/{name}.tikz"));
                        if update {
                            std::fs::write(&tikz_path, &tikz).unwrap();
                        } else if std::fs::read_to_string(&tikz_path).ok().as_deref() != Some(tikz.as_str()) {
                            problems.push(format!("line {}: docs/img/{name}.tikz is out of date", b.line));
                        }
                        if !warnings.is_empty() {
                            problems.push(format!("line {}: {name} draws with warnings: {warnings:?}", b.line));
                        }
                        let path = Path::new("docs").join(&image);
                        if update {
                            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                            std::fs::write(&path, &svg).unwrap();
                        } else if std::fs::read_to_string(&path).ok().as_deref() != Some(svg.as_str()) {
                            problems.push(format!(
                                "line {}: docs/{image} is out of date; run UPDATE_MANUAL=1 cargo test --test manual",
                                b.line
                            ));
                        }
                    }
                    Err(e) => problems.push(format!("line {}: {name} does not draw: {e:?}", b.line)),
                }
            }
            Some((kind, text)) if kind == "error" => match pathwaysketch::to_svg(&b.code) {
                Ok(_) => problems.push(format!("line {}: expected the error '{text}'", b.line)),
                Err(errs) => {
                    let all: Vec<String> = errs.iter().map(|e| e.to_string()).collect();
                    if !all.iter().any(|e| e.contains(text.as_str())) {
                        problems.push(format!("line {}: expected '{text}', got {all:?}", b.line));
                    }
                    // The manual quotes the full message next to the example.
                    if !all.iter().any(|e| manual.contains(&format!("`{e}"))) {
                        problems.push(format!("line {}: the quoted message differs from {all:?}", b.line));
                    }
                }
            },
            _ if b.code.trim_start().starts_with("pathway ") => {
                if let Err(e) = pathwaysketch::compile(&b.code) {
                    problems.push(format!("line {}: example is not valid: {e:?}", b.line));
                }
            }
            _ => {}
        }
    }
    assert!(figures >= 10, "only {figures} figures found");
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// The cofactor table in section 4 shows script lines and their Antimony export.
#[test]
fn cofactor_table_matches_the_export() {
    let manual = std::fs::read_to_string("docs/manual.md").unwrap();
    let section = &manual[manual.find("## 4. Cofactors").unwrap()..manual.find("## 5. Regulation").unwrap()];
    let mut rows = 0;
    for line in section.lines().filter(|l| l.starts_with("| `")) {
        let cells: Vec<&str> = line.split('`').collect();
        let (script, antimony) = (cells[1], cells[3]);
        let ant = pathwaysketch::to_antimony(&format!("pathway T\n  {script}\nend\n")).unwrap();
        assert!(ant.contains(&format!("  {antimony}\n")), "{script} exports as\n{ant}");
        rows += 1;
    }
    assert_eq!(rows, 3);
}
