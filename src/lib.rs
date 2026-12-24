//! Pathway Drawing Script: text in, pathway figure (SVG) or Antimony out.
//!
//! Pipeline: source -> `parser` (statements) -> `model` (checked pathway)
//! -> either `antimony`, or `layout` (a backend-neutral `scene`) -> `svg`.

pub mod antimony;
pub mod ast;
pub mod geom;
pub mod layout;
pub mod lexer;
pub mod model;
pub mod parser;
pub mod scene;
pub mod svg;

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

/// Returns the SVG text and any layout warnings.
pub fn to_svg(src: &str) -> Result<(String, Vec<String>), Vec<Diag>> {
    let out = layout::layout(&compile(src)?)?;
    Ok((svg::render(&out.scene), out.warnings))
}
