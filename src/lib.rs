//! PathwaySketch: text in, pathway figure (SVG) or Antimony out.
//!
//! Pipeline: source -> `parser` (statements) -> `model` (checked pathway)
//! -> either `antimony`, or `layout` (a backend-neutral `scene`) -> `svg`.

pub mod antimony;
pub mod api;
pub mod collapse;
pub mod from_antimony;
pub mod ast;
pub mod editor;
pub mod geom;
pub mod layout;
pub mod lexer;
pub mod model;
pub mod parser;
pub mod pdf;
pub mod scene;
pub mod svg;
pub mod tikz;
#[cfg(target_arch = "wasm32")]
pub mod wasm;

use std::fmt;

/// An error tied to a place in the source. Lines and columns start at 1.
#[derive(Debug, Clone, PartialEq)]
pub struct Diag {
    pub line: usize,
    pub col: usize,
    pub msg: String,
}

impl Diag {
    pub fn new(pos: ast::Pos, msg: impl Into<String>) -> Self {
        Diag { line: pos.line, col: pos.col, msg: msg.into() }
    }
}

impl fmt::Display for Diag {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}:{}: error: {}", self.line, self.col, self.msg)
    }
}

/// Parse and check a script.
pub fn compile(src: &str) -> Result<model::Model, Vec<Diag>> {
    model::Model::build(parser::parse(src)?)
}

pub fn to_antimony(src: &str) -> Result<String, Vec<Diag>> {
    Ok(antimony::export(&compile(src)?))
}

/// Translate an Antimony model into a script, which can then be edited.
pub fn antimony_to_script(src: &str, opts: &from_antimony::Options) -> Result<String, Vec<Diag>> {
    from_antimony::translate(src, opts)
}

/// Above this the layout takes minutes, and the figure could not be read anyway.
pub const MAX_DRAWN_REACTIONS: usize = 500;

/// Lays out a script: the shapes to draw and any layout warnings.
pub fn draw(src: &str) -> Result<layout::Output, Vec<Diag>> {
    let model = compile(src)?;
    if model.reactions.len() > MAX_DRAWN_REACTIONS {
        let msg = format!(
            "the pathway has {} reactions; drawing is limited to {MAX_DRAWN_REACTIONS}. Draw a part of it in a smaller script",
            model.reactions.len()
        );
        return Err(vec![Diag::new(ast::Pos { line: 1, col: 1 }, msg)]);
    }
    layout::layout(&model)
}

/// Returns the SVG text and any layout warnings.
pub fn to_svg(src: &str) -> Result<(String, Vec<String>), Vec<Diag>> {
    let out = draw(src)?;
    Ok((svg::render(&out.scene), out.warnings))
}

/// Returns PDF bytes and any layout warnings. Runs pdflatex (or the program in
/// PATHWAYSKETCH_LATEX), so LaTeX must be installed; the error says so if not.
pub fn to_pdf(src: &str) -> Result<(Vec<u8>, Vec<String>), String> {
    let out = draw(src).map_err(|errs| errs.iter().map(|e| e.to_string()).collect::<Vec<_>>().join("\n"))?;
    let bytes = pdf::compile(&tikz::document(&out.scene), &pdf::latex_program())?;
    Ok((bytes, out.warnings))
}

/// Returns TikZ and any layout warnings: a standalone document, or only the
/// `tikzpicture` for `\input` in another document.
pub fn to_tikz(src: &str, standalone: bool) -> Result<(String, Vec<String>), Vec<Diag>> {
    let out = draw(src)?;
    let text = if standalone { tikz::document(&out.scene) } else { tikz::picture(&out.scene) };
    Ok((text, out.warnings))
}
