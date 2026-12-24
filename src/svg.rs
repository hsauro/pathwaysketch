//! Scene to SVG.

use crate::geom::Cubic;
use crate::scene::{Scene, Shape};

const MARGIN: f64 = 20.0;

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Two decimals, without trailing zeros.
fn n(v: f64) -> String {
    let s = format!("{v:.2}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

fn segment(c: &Cubic) -> String {
    let line = Cubic::line(c.0, c.3);
    if (c.1 - line.1).len() < 0.01 && (c.2 - line.2).len() < 0.01 {
        return format!(" L{} {}", n(c.3.x), n(c.3.y));
    }
    format!(" C{} {} {} {} {} {}", n(c.1.x), n(c.1.y), n(c.2.x), n(c.2.y), n(c.3.x), n(c.3.y))
}

fn element(s: &Shape) -> String {
    match s {
        Shape::Curve { curve, stroke, width } => {
            let start = curve[0].0;
            let segments: String = curve.iter().map(segment).collect();
            format!(
                "<path d=\"M{} {}{segments}\" fill=\"none\" stroke=\"{stroke}\" stroke-width=\"{}\"/>",
                n(start.x), n(start.y), n(*width)
            )
        }
        Shape::Polygon { points, fill } => {
            let pts: Vec<String> = points.iter().map(|q| format!("{},{}", n(q.x), n(q.y))).collect();
            format!("<polygon points=\"{}\" fill=\"{fill}\"/>", pts.join(" "))
        }
        Shape::Circle { c, r, fill, stroke, width } => format!(
            "<circle cx=\"{}\" cy=\"{}\" r=\"{}\" fill=\"{fill}\" stroke=\"{stroke}\" stroke-width=\"{}\"/>",
            n(c.x), n(c.y), n(*r), n(*width)
        ),
        Shape::Box { rect: r, radius, fill, stroke, width, dashed } => format!(
            "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"{}\" fill=\"{fill}\" stroke=\"{stroke}\" stroke-width=\"{}\"{}/>",
            n(r.c.x - r.hw), n(r.c.y - r.hh), n(2.0 * r.hw), n(2.0 * r.hh), n(*radius), n(*width),
            if *dashed { " stroke-dasharray=\"6 4\"" } else { "" }
        ),
        Shape::Ellipse { rect: r, fill, stroke, width } => format!(
            "<ellipse cx=\"{}\" cy=\"{}\" rx=\"{}\" ry=\"{}\" fill=\"{fill}\" stroke=\"{stroke}\" stroke-width=\"{}\"/>",
            n(r.c.x), n(r.c.y), n(r.hw), n(r.hh), n(*width)
        ),
        // The baseline is set by hand: some viewers ignore dominant-baseline.
        Shape::Text { c, text, size, fill, italic } => format!(
            "<text x=\"{}\" y=\"{}\" font-size=\"{}\" text-anchor=\"middle\" fill=\"{fill}\"{}>{}</text>",
            n(c.x), n(c.y + size * 0.35), n(*size),
            if *italic { " font-style=\"italic\"" } else { "" },
            esc(text)
        ),
    }
}

pub fn render(scene: &Scene) -> String {
    let (lo, hi) = scene.bounds();
    let (w, h) = (n(hi.x - lo.x + 2.0 * MARGIN), n(hi.y - lo.y + 2.0 * MARGIN));
    let (x, y) = (n(lo.x - MARGIN), n(lo.y - MARGIN));
    let body: String = scene.shapes.iter().map(|s| format!("  {}\n", element(s))).collect();
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"{x} {y} {w} {h}\" \
         font-family=\"Helvetica, Arial, sans-serif\">\n{body}</svg>\n"
    )
}
