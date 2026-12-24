//! PDF by running pdflatex on the standalone TikZ document. Needs a LaTeX
//! installation (TeX Live or MiKTeX); without one, a clear error says so.

use std::io::ErrorKind;
use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

/// The LaTeX program used when the PATHWAYSKETCH_LATEX environment variable is not set.
pub const DEFAULT_LATEX: &str = "pdflatex";

pub fn latex_program() -> String {
    std::env::var("PATHWAYSKETCH_LATEX").ok().filter(|p| !p.trim().is_empty()).unwrap_or(DEFAULT_LATEX.into())
}

pub fn missing_latex_message(program: &str) -> String {
    format!(
        "PDF output needs LaTeX, but '{program}' was not found.\n\
         Install TeX Live (https://tug.org/texlive/) or MiKTeX (https://miktex.org/), or:\n\
         \x20 - write .svg instead, which needs nothing else, or\n\
         \x20 - write .tex and compile it with pdflatex on a computer that has LaTeX.\n\
         If LaTeX is installed but not on the PATH, set PATHWAYSKETCH_LATEX to the full path of pdflatex."
    )
}

/// A folder of our own for one run; removed afterwards.
struct Workdir(PathBuf);

impl Drop for Workdir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Compile a standalone LaTeX document with `program` and return the PDF bytes.
pub fn compile(tex: &str, program: &str) -> Result<Vec<u8>, String> {
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let dir = Workdir(std::env::temp_dir().join(format!("pathwaysketch-{}-{stamp}", std::process::id())));
    std::fs::create_dir_all(&dir.0).map_err(|e| format!("cannot make a temporary folder: {e}"))?;
    std::fs::write(dir.0.join("figure.tex"), tex).map_err(|e| format!("cannot write the LaTeX file: {e}"))?;
    let run = Command::new(program)
        .args(["-interaction=nonstopmode", "-halt-on-error", "figure.tex"])
        .current_dir(&dir.0)
        .output();
    let out = match run {
        Ok(out) => out,
        Err(e) if e.kind() == ErrorKind::NotFound => return Err(missing_latex_message(program)),
        Err(e) => return Err(format!("could not run '{program}': {e}")),
    };
    let pdf = std::fs::read(dir.0.join("figure.pdf"));
    match pdf {
        Ok(bytes) if out.status.success() => Ok(bytes),
        _ => {
            // The lines starting with '!' say what went wrong.
            let log = std::fs::read_to_string(dir.0.join("figure.log")).unwrap_or_default();
            let lines: Vec<&str> = log.lines().skip_while(|l| !l.starts_with('!')).take(6).collect();
            let detail = if lines.is_empty() { String::from_utf8_lossy(&out.stdout).into_owned() } else { lines.join("\n") };
            Err(format!(
                "'{program}' could not make the PDF:\n{}\nA LaTeX package may be missing (tikz, standalone, helvet). \
                 Writing .tex keeps the document for a closer look.",
                detail.trim()
            ))
        }
    }
}
