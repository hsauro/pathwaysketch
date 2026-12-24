use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "usage: pds INPUT.pds [-o OUTPUT]

Writes INPUT.svg unless -o is given. The output extension picks the format:
  .svg   figure
  .ant   Antimony model
An existing output file is replaced.";

fn same_file(a: &Path, b: &Path) -> bool {
    matches!((a.canonicalize(), b.canonicalize()), (Ok(x), Ok(y)) if x == y)
}

fn run() -> Result<(), String> {
    let mut input: Option<PathBuf> = None;
    let mut output: Option<PathBuf> = None;
    let mut args = std::env::args_os().skip(1);
    while let Some(a) = args.next() {
        match a.to_str() {
            Some("-h" | "--help") => {
                println!("{USAGE}");
                return Ok(());
            }
            Some("-o") => output = Some(args.next().ok_or("-o needs a file name")?.into()),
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
    let src = std::fs::read_to_string(&input).map_err(|e| format!("{}: {e}", input.display()))?;
    let diags = |errs: Vec<pathway_drawing_script::Diag>| {
        errs.iter().map(|e| format!("{}:{e}", input.display())).collect::<Vec<_>>().join("\n")
    };
    let text = match output.extension().and_then(|e| e.to_str()) {
        Some("svg") => {
            let (svg, warnings) = pathway_drawing_script::to_svg(&src).map_err(diags)?;
            for w in warnings {
                eprintln!("{}: warning: {w}", input.display());
            }
            svg
        }
        Some("ant") => pathway_drawing_script::to_antimony(&src).map_err(diags)?,
        _ => return Err(format!("{}: the output must end in .svg or .ant", output.display())),
    };
    std::fs::write(&output, text).map_err(|e| format!("{}: {e}", output.display()))?;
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
