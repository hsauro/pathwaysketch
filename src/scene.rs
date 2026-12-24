//! What to draw, independent of the output format. A TikZ or PDF backend only
//! needs to handle these few shapes.

use crate::geom::{p, Cubic, Rect, P};

#[derive(Debug, Clone)]
pub enum Shape {
    /// Connected segments, each starting where the last one ended.
    Curve { curve: Vec<Cubic>, stroke: String, width: f64 },
    Polygon { points: Vec<P>, fill: String },
    Circle { c: P, r: f64, fill: String, stroke: String, width: f64 },
    Box { rect: Rect, radius: f64, fill: String, stroke: String, width: f64, dashed: bool },
    Ellipse { rect: Rect, fill: String, stroke: String, width: f64 },
    /// Centered on `c` both ways.
    Text { c: P, text: String, size: f64, fill: String, italic: bool },
}

#[derive(Debug, Clone, Default)]
pub struct Scene {
    pub shapes: Vec<Shape>,
}

/// Helvetica advance widths for ASCII 32..=126, in 1/1000 em.
const WIDTHS: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556, 556,
    556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556, 1015, 667, 667, 722, 722, 667, 611, 778,
    722, 278, 500, 667, 556, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611, 278,
    278, 278, 469, 556, 333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500, 222, 833, 556, 556,
    556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584,
];

pub fn text_width(s: &str, size: f64) -> f64 {
    let unit = |c: char| match c {
        ' '..='~' => WIDTHS[c as usize - 32] as f64,
        _ => 650.0,
    };
    s.chars().map(unit).sum::<f64>() * size / 1000.0
}

impl Scene {
    /// Smallest and largest corner of everything drawn.
    pub fn bounds(&self) -> (P, P) {
        let (mut lo, mut hi) = (p(f64::MAX, f64::MAX), p(f64::MIN, f64::MIN));
        let mut add = |q: P, dx: f64, dy: f64| {
            lo = p(lo.x.min(q.x - dx), lo.y.min(q.y - dy));
            hi = p(hi.x.max(q.x + dx), hi.y.max(q.y + dy));
        };
        for s in &self.shapes {
            match s {
                Shape::Curve { curve, width, .. } => curve.iter().flat_map(|c| c.samples()).for_each(|q| add(q, *width, *width)),
                Shape::Polygon { points, .. } => points.iter().for_each(|q| add(*q, 0.0, 0.0)),
                Shape::Circle { c, r, .. } => add(*c, *r, *r),
                Shape::Box { rect, .. } | Shape::Ellipse { rect, .. } => add(rect.c, rect.hw, rect.hh),
                Shape::Text { c, text, size, .. } => add(*c, text_width(text, *size) / 2.0, size * 0.6),
            }
        }
        (lo, hi)
    }
}
