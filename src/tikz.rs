//! Scene to TikZ: a `tikzpicture`, or a standalone document around one.
//!
//! Scene units are SVG pixels with y pointing down. The picture keeps those
//! numbers and scales them with `x=0.75pt, y=-0.75pt` (1px = 0.75pt).

use crate::geom::{Cubic, P};
use crate::scene::{Scene, Shape};
use std::collections::BTreeMap;
use std::fmt::Write;

const PT: f64 = 0.75;

/// SVG color names as RGB fractions, from xcolor's svgnam.def.
const NAMED: &[(&str, &str)] = &[
    ("aliceblue", ".94,.972,1"),
    ("antiquewhite", ".98,.92,.844"),
    ("aqua", "0,1,1"),
    ("aquamarine", ".498,1,.83"),
    ("azure", ".94,1,1"),
    ("beige", ".96,.96,.864"),
    ("bisque", "1,.894,.77"),
    ("black", "0,0,0"),
    ("blanchedalmond", "1,.92,.804"),
    ("blue", "0,0,1"),
    ("blueviolet", ".54,.17,.888"),
    ("brown", ".648,.165,.165"),
    ("burlywood", ".87,.72,.53"),
    ("cadetblue", ".372,.62,.628"),
    ("chartreuse", ".498,1,0"),
    ("chocolate", ".824,.41,.116"),
    ("coral", "1,.498,.312"),
    ("cornflowerblue", ".392,.585,.93"),
    ("cornsilk", "1,.972,.864"),
    ("crimson", ".864,.08,.235"),
    ("cyan", "0,1,1"),
    ("darkblue", "0,0,.545"),
    ("darkcyan", "0,.545,.545"),
    ("darkgoldenrod", ".72,.525,.044"),
    ("darkgray", ".664,.664,.664"),
    ("darkgreen", "0,.392,0"),
    ("darkgrey", ".664,.664,.664"),
    ("darkkhaki", ".74,.716,.42"),
    ("darkmagenta", ".545,0,.545"),
    ("darkolivegreen", ".332,.42,.185"),
    ("darkorange", "1,.55,0"),
    ("darkorchid", ".6,.196,.8"),
    ("darkred", ".545,0,0"),
    ("darksalmon", ".912,.59,.48"),
    ("darkseagreen", ".56,.736,.56"),
    ("darkslateblue", ".284,.24,.545"),
    ("darkslategray", ".185,.31,.31"),
    ("darkslategrey", ".185,.31,.31"),
    ("darkturquoise", "0,.808,.82"),
    ("darkviolet", ".58,0,.828"),
    ("deeppink", "1,.08,.576"),
    ("deepskyblue", "0,.75,1"),
    ("dimgray", ".41,.41,.41"),
    ("dimgrey", ".41,.41,.41"),
    ("dodgerblue", ".116,.565,1"),
    ("firebrick", ".698,.132,.132"),
    ("floralwhite", "1,.98,.94"),
    ("forestgreen", ".132,.545,.132"),
    ("fuchsia", "1,0,1"),
    ("gainsboro", ".864,.864,.864"),
    ("ghostwhite", ".972,.972,1"),
    ("gold", "1,.844,0"),
    ("goldenrod", ".855,.648,.125"),
    ("gray", ".5,.5,.5"),
    ("green", "0,.5,0"),
    ("greenyellow", ".68,1,.185"),
    ("grey", ".5,.5,.5"),
    ("honeydew", ".94,1,.94"),
    ("hotpink", "1,.41,.705"),
    ("indianred", ".804,.36,.36"),
    ("indigo", ".294,0,.51"),
    ("ivory", "1,1,.94"),
    ("khaki", ".94,.9,.55"),
    ("lavender", ".9,.9,.98"),
    ("lavenderblush", "1,.94,.96"),
    ("lawngreen", ".488,.99,0"),
    ("lemonchiffon", "1,.98,.804"),
    ("lightblue", ".68,.848,.9"),
    ("lightcoral", ".94,.5,.5"),
    ("lightcyan", ".88,1,1"),
    ("lightgoldenrodyellow", ".98,.98,.824"),
    ("lightgray", ".828,.828,.828"),
    ("lightgreen", ".565,.932,.565"),
    ("lightgrey", ".828,.828,.828"),
    ("lightpink", "1,.712,.756"),
    ("lightsalmon", "1,.628,.48"),
    ("lightseagreen", ".125,.698,.668"),
    ("lightskyblue", ".53,.808,.98"),
    ("lightslategray", ".468,.532,.6"),
    ("lightslategrey", ".468,.532,.6"),
    ("lightsteelblue", ".69,.77,.87"),
    ("lightyellow", "1,1,.88"),
    ("lime", "0,1,0"),
    ("limegreen", ".196,.804,.196"),
    ("linen", ".98,.94,.9"),
    ("magenta", "1,0,1"),
    ("maroon", ".5,0,0"),
    ("mediumaquamarine", ".4,.804,.668"),
    ("mediumblue", "0,0,.804"),
    ("mediumorchid", ".73,.332,.828"),
    ("mediumpurple", ".576,.44,.86"),
    ("mediumseagreen", ".235,.7,.444"),
    ("mediumslateblue", ".484,.408,.932"),
    ("mediumspringgreen", "0,.98,.604"),
    ("mediumturquoise", ".284,.82,.8"),
    ("mediumvioletred", ".78,.084,.52"),
    ("midnightblue", ".098,.098,.44"),
    ("mintcream", ".96,1,.98"),
    ("mistyrose", "1,.894,.884"),
    ("moccasin", "1,.894,.71"),
    ("navajowhite", "1,.87,.68"),
    ("navy", "0,0,.5"),
    ("oldlace", ".992,.96,.9"),
    ("olive", ".5,.5,0"),
    ("olivedrab", ".42,.556,.136"),
    ("orange", "1,.648,0"),
    ("orangered", "1,.27,0"),
    ("orchid", ".855,.44,.84"),
    ("palegoldenrod", ".932,.91,.668"),
    ("palegreen", ".596,.985,.596"),
    ("paleturquoise", ".688,.932,.932"),
    ("palevioletred", ".86,.44,.576"),
    ("papayawhip", "1,.936,.835"),
    ("peachpuff", "1,.855,.725"),
    ("peru", ".804,.52,.248"),
    ("pink", "1,.752,.796"),
    ("plum", ".868,.628,.868"),
    ("powderblue", ".69,.88,.9"),
    ("purple", ".5,0,.5"),
    ("rebeccapurple", ".4,.2,.6"),
    ("red", "1,0,0"),
    ("rosybrown", ".736,.56,.56"),
    ("royalblue", ".255,.41,.884"),
    ("saddlebrown", ".545,.27,.075"),
    ("salmon", ".98,.5,.448"),
    ("sandybrown", ".956,.644,.376"),
    ("seagreen", ".18,.545,.34"),
    ("seashell", "1,.96,.932"),
    ("sienna", ".628,.32,.176"),
    ("silver", ".752,.752,.752"),
    ("skyblue", ".53,.808,.92"),
    ("slateblue", ".415,.352,.804"),
    ("slategray", ".44,.5,.565"),
    ("slategrey", ".44,.5,.565"),
    ("snow", "1,.98,.98"),
    ("springgreen", "0,1,.498"),
    ("steelblue", ".275,.51,.705"),
    ("tan", ".824,.705,.55"),
    ("teal", "0,.5,.5"),
    ("thistle", ".848,.75,.848"),
    ("tomato", "1,.39,.28"),
    ("turquoise", ".25,.88,.815"),
    ("violet", ".932,.51,.932"),
    ("wheat", ".96,.87,.7"),
    ("white", "1,1,1"),
    ("whitesmoke", ".96,.96,.96"),
    ("yellow", "1,1,0"),
    ("yellowgreen", ".604,.804,.196"),
];

/// A color as used in a scene ("#RRGGBB" or an SVG color name) as 0-255 RGB,
/// or None for "none" or an unknown name.
pub fn rgb(color: &str) -> Option<[u8; 3]> {
    let c = color.to_ascii_lowercase();
    if let Some(hex) = c.strip_prefix('#') {
        let v = u32::from_str_radix(hex, 16).ok()?;
        return (hex.len() == 6).then(|| [(v >> 16) as u8, (v >> 8) as u8, v as u8]);
    }
    let (_, frac) = NAMED.iter().find(|(name, _)| *name == c)?;
    let mut out = [0u8; 3];
    for (o, f) in out.iter_mut().zip(frac.split(',')) {
        *o = (f.parse::<f64>().ok()? * 255.0).round() as u8;
    }
    Some(out)
}

/// Two decimals, without trailing zeros.
fn n(v: f64) -> String {
    let s = format!("{v:.2}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

fn pt(px: f64) -> String {
    format!("{}pt", n(px * PT))
}

fn at(q: P) -> String {
    format!("({},{})", n(q.x), n(q.y))
}

/// LaTeX special characters in text.
fn esc(s: &str) -> String {
    let mut o = String::new();
    for c in s.chars() {
        match c {
            '\\' => o.push_str("\\textbackslash{}"),
            '{' | '}' | '$' | '&' | '#' | '_' | '%' => {
                o.push('\\');
                o.push(c);
            }
            '^' => o.push_str("\\^{}"),
            '~' => o.push_str("\\textasciitilde{}"),
            _ => o.push(c),
        }
    }
    o
}

/// Gives each color a TikZ name and remembers its definition.
#[derive(Default)]
struct Colors {
    defs: BTreeMap<String, String>,
}

impl Colors {
    /// None for no color at all.
    fn get(&mut self, c: &str) -> Option<String> {
        let c = c.to_ascii_lowercase();
        if c.is_empty() || c == "none" {
            return None;
        }
        let def = if let Some(hex) = c.strip_prefix('#') {
            format!("{{HTML}}{{{}}}", hex.to_ascii_uppercase())
        } else {
            let rgb = NAMED.iter().find(|(name, _)| *name == c).map_or("0,0,0", |(_, v)| *v);
            format!("{{rgb}}{{{rgb}}}")
        };
        let name = format!("psk{}", c.trim_start_matches('#'));
        self.defs.insert(name.clone(), def);
        Some(name)
    }
}

fn path(curve: &[Cubic]) -> String {
    let mut o = at(curve[0].0);
    for c in curve {
        let line = Cubic::line(c.0, c.3);
        if (c.1 - line.1).len() < 0.01 && (c.2 - line.2).len() < 0.01 {
            let _ = write!(o, " -- {}", at(c.3));
        } else {
            let _ = write!(o, " .. controls {} and {} .. {}", at(c.1), at(c.2), at(c.3));
        }
    }
    o
}

/// `fill=..., draw=...` options for a closed shape, or None if it shows nothing.
fn paint(colors: &mut Colors, fill: &str, stroke: &str, width: f64) -> Option<String> {
    let mut opts = Vec::new();
    if let Some(f) = colors.get(fill) {
        opts.push(format!("fill={f}"));
    }
    if let Some(s) = colors.get(stroke).filter(|_| width > 0.0) {
        opts.push(format!("draw={s}, line width={}", pt(width)));
    }
    if opts.is_empty() { None } else { Some(opts.join(", ")) }
}

fn element(s: &Shape, colors: &mut Colors) -> Option<String> {
    Some(match s {
        Shape::Curve { curve, stroke, width } => {
            let c = colors.get(stroke)?;
            format!("\\draw[{c}, line width={}] {};", pt(*width), path(curve))
        }
        Shape::Polygon { points, fill } => {
            let c = colors.get(fill)?;
            let pts: Vec<String> = points.iter().map(|q| at(*q)).collect();
            format!("\\fill[{c}] {} -- cycle;", pts.join(" -- "))
        }
        Shape::Circle { c, r, fill, stroke, width } => {
            let p = paint(colors, fill, stroke, *width)?;
            format!("\\path[{p}] {} circle[radius={}];", at(*c), pt(*r))
        }
        Shape::Box { rect: r, radius, fill, stroke, width, dashed } => {
            let mut p = paint(colors, fill, stroke, *width)?;
            if *radius > 0.0 {
                let _ = write!(p, ", rounded corners={}", pt(*radius));
            }
            if *dashed {
                let _ = write!(p, ", dash pattern=on {} off {}", pt(6.0), pt(4.0));
            }
            let (lo, hi) = (r.c - P { x: r.hw, y: r.hh }, r.c + P { x: r.hw, y: r.hh });
            format!("\\path[{p}] {} rectangle {};", at(lo), at(hi))
        }
        Shape::Ellipse { rect: r, fill, stroke, width } => {
            let p = paint(colors, fill, stroke, *width)?;
            format!("\\path[{p}] {} ellipse[x radius={}, y radius={}];", at(r.c), pt(r.hw), pt(r.hh))
        }
        Shape::Text { c, text, size, fill, italic } => {
            let color = colors.get(fill).unwrap_or_else(|| "black".into());
            let f = size * PT;
            let shape = if *italic { "\\itshape" } else { "" };
            format!(
                "\\node[text={color}, inner sep=0pt, text height=0.7em, text depth=0.2em, \
                 font=\\sffamily\\fontsize{{{}}}{{{}}}\\selectfont{shape}] at {} {{{}}};",
                n(f),
                n(f * 1.2),
                at(*c),
                esc(text)
            )
        }
    })
}

/// The picture alone, for `\input` in a document that loads TikZ.
pub fn picture(scene: &Scene) -> String {
    let mut colors = Colors::default();
    let body: Vec<String> = scene.shapes.iter().filter_map(|s| element(s, &mut colors)).collect();
    let mut o = String::new();
    o.push_str("% Made by pathwaysketch. Needs \\usepackage{tikz}; the fonts follow the document.\n");
    let _ = writeln!(o, "\\begin{{tikzpicture}}[x={PT}pt, y=-{PT}pt, line cap=round, line join=round]");
    for (name, def) in &colors.defs {
        let _ = writeln!(o, "  \\definecolor{{{name}}}{def}");
    }
    for line in body {
        let _ = writeln!(o, "  {line}");
    }
    o.push_str("\\end{tikzpicture}\n");
    o
}

/// A document that compiles on its own with pdflatex. Helvetica matches the
/// text widths the layout assumed.
pub fn document(scene: &Scene) -> String {
    format!(
        "\\documentclass[tikz, border=4pt]{{standalone}}\n\\usepackage[T1]{{fontenc}}\n\\usepackage{{helvet}}\n\
         \\renewcommand{{\\familydefault}}{{\\sfdefault}}\n\\begin{{document}}\n{}\\end{{document}}\n",
        picture(scene)
    )
}
