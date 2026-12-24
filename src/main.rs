use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "usage: pathwaysketch INPUT [-o OUTPUT] [options]
       pathwaysketch edit [FILE] [--no-browser]

edit opens an editor in the browser, with the script beside a live figure.
FILE is a script (.pds), created when first saved if it does not exist; the
default is untitled.pds. An Antimony FILE (.ant) is imported into a new script
with the same name and the .pds extension.

INPUT is a script (.pds) or an Antimony model (.ant, .antimony, or any file
with --antimony). Writes INPUT.svg unless -o is given. The output extension
picks the format:
  .svg   figure
  .tikz  TikZ picture, for \\input in a LaTeX document that loads tikz
  .tex   LaTeX document with the TikZ picture; compiles alone with pdflatex
  .pdf   PDF, made by running pdflatex: needs LaTeX (TeX Live or MiKTeX).
         Without LaTeX, write .svg, or .tex to compile elsewhere.
  .ant   Antimony model
  .pds   script (from Antimony input), to edit and draw later
An existing output file is replaced.

Options for Antimony input:
  --antimony          read INPUT as Antimony whatever its extension
  --cofactors LIST    comma-separated species to draw as cofactors, replacing
                      the built-in list (ATP, ADP, NAD, NADH, CoA, Pi, H2O, ...);
                      'none' for no cofactors
  --ids               label species with their ids, not their display names";

/// Reads a text file. A file that is not UTF-8 (often a Windows encoding, with
/// accents in notes or comments) is read anyway, with a warning.
fn read_text(path: &Path) -> Result<String, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    match String::from_utf8(bytes) {
        Ok(text) => Ok(text),
        Err(e) => {
            eprintln!(
                "{}: warning: the file is not UTF-8; characters that could not be read were replaced",
                path.display()
            );
            Ok(String::from_utf8_lossy(e.as_bytes()).into_owned())
        }
    }
}

fn same_file(a: &Path, b: &Path) -> bool {
    matches!((a.canonicalize(), b.canonicalize()), (Ok(x), Ok(y)) if x == y)
}

/// `pathwaysketch edit [FILE] [--no-browser]`
fn edit(args: Vec<std::ffi::OsString>) -> Result<(), String> {
    let mut file: Option<PathBuf> = None;
    let mut browser = true;
    for a in args {
        match a.to_str() {
            Some("--no-browser") => browser = false,
            Some(s) if s.starts_with('-') => return Err(format!("unknown option {s}\n{USAGE}")),
            _ if file.is_none() => file = Some(a.into()),
            _ => return Err(format!("edit takes one file\n{USAGE}")),
        }
    }
    let file = file.unwrap_or_else(|| PathBuf::from("untitled.pds"));
    let ext = file.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let (path, initial) = if ext == "ant" || ext == "antimony" {
        let script = file.with_extension("pds");
        if script.exists() {
            return Err(format!(
                "{} already exists, so the import would replace it. Edit it directly, or move it first.",
                script.display()
            ));
        }
        let src = read_text(&file)?;
        let opts = pathwaysketch::from_antimony::Options {
            name: file.file_stem().and_then(|s| s.to_str()).unwrap_or("Imported").to_string(),
            source: file.file_name().and_then(|s| s.to_str()).unwrap_or("").to_string(),
            ..Default::default()
        };
        let text = pathwaysketch::antimony_to_script(&src, &opts).map_err(|errs| {
            errs.iter().map(|e| format!("{}: error: {}", file.display(), e.msg)).collect::<Vec<_>>().join("\n")
        })?;
        println!("Imported {}; Save writes {}", file.display(), script.display());
        (script, text)
    } else {
        if file.is_dir() {
            return Err(format!("{} is a folder; give a file name", file.display()));
        }
        if !file.exists() {
            println!("{} does not exist yet; it is created when you save", file.display());
        }
        (file, pathwaysketch::editor::STARTER.to_string())
    };
    pathwaysketch::editor::run(pathwaysketch::editor::Editor::new(path, initial), browser)
}

fn run() -> Result<(), String> {
    let all: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    if all.first().and_then(|a| a.to_str()) == Some("edit") {
        return edit(all[1..].to_vec());
    }
    let mut input: Option<PathBuf> = None;
    let mut output: Option<PathBuf> = None;
    let mut force_antimony = false;
    let mut opts = pathwaysketch::from_antimony::Options::default();
    let mut args = std::env::args_os().skip(1);
    while let Some(a) = args.next() {
        match a.to_str() {
            Some("-h" | "--help") => {
                println!("{USAGE}");
                return Ok(());
            }
            Some("-o") => output = Some(args.next().ok_or("-o needs a file name")?.into()),
            Some("--antimony") => force_antimony = true,
            Some("--ids") => opts.labels = false,
            Some("--cofactors") => {
                let list = args.next().and_then(|a| a.into_string().ok()).ok_or("--cofactors needs a list")?;
                let names = list.split(',').map(|n| n.trim().to_string()).filter(|n| !n.is_empty() && n != "none");
                opts.cofactors = Some(names.collect());
            }
            Some(s) if s.starts_with('-') => return Err(format!("unknown option {s}\n{USAGE}")),
            _ if input.is_none() => input = Some(a.into()),
            _ => return Err(format!("only one input file is allowed\n{USAGE}")),
        }
    }
    let input = input.ok_or(USAGE)?;
    let output = output.unwrap_or_else(|| input.with_extension("svg"));
    if same_file(&input, &output) {
        return Err("the output would replace the input file".into());
    }
    let mut src = read_text(&input)?;
    let ext = |p: &Path| p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let from_antimony = force_antimony || ["ant", "antimony"].contains(&ext(&input).as_str());
    if from_antimony {
        let stem = input.file_stem().and_then(|s| s.to_str()).unwrap_or("Imported");
        opts.name = stem.to_string();
        opts.source = input.file_name().and_then(|s| s.to_str()).unwrap_or("").to_string();
        let errs = |errs: Vec<pathwaysketch::Diag>| {
            errs.iter().map(|e| format!("{}: error: {}", input.display(), e.msg)).collect::<Vec<_>>().join("\n")
        };
        src = pathwaysketch::antimony_to_script(&src, &opts).map_err(errs)?;
    } else if ext(&output) == "pds" {
        return Err("a .pds output needs Antimony input".into());
    }
    let diags = |errs: Vec<pathwaysketch::Diag>| {
        errs.iter().map(|e| format!("{}:{e}", input.display())).collect::<Vec<_>>().join("\n")
    };
    let warn = |warnings: Vec<String>| {
        for w in warnings {
            eprintln!("{}: warning: {w}", input.display());
        }
    };
    let bytes: Vec<u8> = match output.extension().and_then(|e| e.to_str()) {
        Some("pdf") => {
            // Diagnostics already carry line:col; add the file name in front.
            let (bytes, warnings) = pathwaysketch::to_pdf(&src).map_err(|e| {
                if e.contains(": error: ") {
                    e.lines().map(|l| format!("{}:{l}", input.display())).collect::<Vec<_>>().join("\n")
                } else {
                    e
                }
            })?;
            warn(warnings);
            bytes
        }
        Some(kind @ ("svg" | "tikz" | "tex")) => {
            let (text, warnings) = match kind {
                "svg" => pathwaysketch::to_svg(&src),
                k => pathwaysketch::to_tikz(&src, k == "tex"),
            }
            .map_err(diags)?;
            warn(warnings);
            text.into_bytes()
        }
        Some("ant") => pathwaysketch::to_antimony(&src).map_err(diags)?.into_bytes(),
        Some("pds") => src.into_bytes(),
        _ => return Err(format!("{}: the output must end in .svg, .pdf, .tikz, .tex, .ant or .pds", output.display())),
    };
    std::fs::write(&output, bytes).map_err(|e| format!("{}: {e}", output.display()))?;
    println!("wrote {}", output.display());
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
