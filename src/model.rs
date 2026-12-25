//! The checked pathway: every name resolved, every rule that the grammar
//! cannot express enforced.

use crate::ast::*;
use crate::Diag;
use std::collections::{HashMap, HashSet};

/// Names Antimony refuses as identifiers (checked against libAntimony 3.2.1).
pub const RESERVED: &[&str] = &[
    "DNA", "FALSE", "False", "INF", "NAN", "NaN", "TRUE", "True", "abs", "acos", "acot", "acsc", "after", "and",
    "arccos", "arccosh", "arccot", "arccoth", "arccsc", "arccsch", "arcsec", "arcsech", "arcsin", "arcsinh",
    "arctan", "arctanh", "area", "asec", "asin", "at", "atan", "avogadro", "bernoulli", "binomial",
    "cauchy", "ceil", "ceiling", "chisquare", "compartment", "const", "constraint", "cos", "cosh", "cot",
    "coth", "csc", "csch", "delay", "delete", "divide", "end", "eq", "event", "exp", "exponential",
    "exponentiale", "ext", "extent", "factorial", "false", "floor", "formula", "function", "gamma", "gene",
    "geq", "gt", "has", "implies", "import", "in", "inf", "infinity", "is", "laplace", "length", "leq",
    "ln", "log", "log10", "lognormal", "lt", "max", "maximize", "min", "minimize", "minus", "model",
    "module", "nan", "neq", "normal", "not", "notanumber", "operator", "or", "pi", "piecewise", "plus",
    "poisson", "pow", "power", "quotient", "rateOf", "rayleigh", "reaction", "rem", "root", "sec", "sech",
    "sin", "sinh", "species", "sqr", "sqrt", "substance", "substanceOnly", "tan", "tanh", "time",
    "time_unit", "times", "true", "truncatedNormal", "uniform", "unit", "var", "volume", "xor",
];

#[derive(Debug, Clone)]
pub struct Species {
    pub id: String,
    pub label: String,
    pub compartment: Option<usize>,
    /// Takes part in some reaction outside [...].
    pub main: bool,
}

#[derive(Debug, Clone)]
pub struct Part {
    pub sp: usize,
    pub stoich: Option<String>,
    pub fixed: bool,
}

#[derive(Debug, Clone)]
pub struct Reaction {
    pub id: String,
    pub label: String,
    pub reversible: bool,
    pub reactants: Vec<Part>,
    pub products: Vec<Part>,
    pub cof_in: Vec<Part>,
    pub cof_out: Vec<Part>,
    pub rate: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Regulation {
    /// Set when the regulation is named (`name: A -o R`).
    pub name: Option<String>,
    pub sp: usize,
    pub rxn: usize,
    pub activates: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Item {
    Species(usize),
    Reaction(usize),
    Compartment(usize),
    Regulation(usize),
}

#[derive(Debug, Clone)]
pub enum How {
    Relative { rel: Relation, target: Item, by: Option<f64> },
    At(f64, f64),
}

#[derive(Debug, Clone)]
pub struct Place {
    pub sp: usize,
    pub how: How,
    pub pos: Pos,
}

#[derive(Debug, Clone)]
pub struct Align {
    pub row: bool,
    pub members: Vec<usize>,
    pub pos: Pos,
}

#[derive(Debug, Clone)]
pub struct Cycle {
    pub clockwise: bool,
    pub members: Vec<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Shape {
    Rounded,
    Rect,
    Ellipse,
    None,
}

/// How a regulation that starts at a species in the main flow is drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Route {
    /// Horizontal and vertical segments.
    Straight,
    Curved,
    /// One straight line (regulations only).
    Direct,
}

/// Which side of the figure a routed regulation line goes around.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Side {
    Left,
    Right,
    Above,
    Below,
}

/// Only the properties that were set; `over` layers one style on another.
#[derive(Debug, Clone, Default)]
pub struct Style {
    pub fill: Option<String>,
    pub stroke: Option<String>,
    pub width: Option<f64>,
    pub shape: Option<Shape>,
    pub font: Option<f64>,
    pub double_arrow: Option<bool>,
    pub route: Option<Route>,
    pub via: Option<Side>,
    /// How far a reaction's cofactors sit from its middle, in pixels.
    pub spread: Option<f64>,
}

impl Style {
    pub fn over(self, base: &Style) -> Style {
        Style {
            fill: self.fill.or_else(|| base.fill.clone()),
            stroke: self.stroke.or_else(|| base.stroke.clone()),
            width: self.width.or(base.width),
            shape: self.shape.or(base.shape),
            font: self.font.or(base.font),
            double_arrow: self.double_arrow.or(base.double_arrow),
            route: self.route.or(base.route),
            via: self.via.or(base.via),
            spread: self.spread.or(base.spread),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Styles {
    pub species: Style,
    pub reactions: Style,
    pub cofactors: Style,
    pub regulations: Style,
    pub by_species: HashMap<usize, Style>,
    pub by_reaction: HashMap<usize, Style>,
    pub by_regulation: HashMap<usize, Style>,
}

#[derive(Debug, Clone, Default)]
pub struct Model {
    pub name: String,
    pub species: Vec<Species>,
    pub reactions: Vec<Reaction>,
    pub regulations: Vec<Regulation>,
    pub compartments: Vec<String>,
    pub assigns: Vec<(String, String)>,
    /// Antimony function definitions, as written.
    pub functions: Vec<String>,
    /// Labels set with `is`, in source order.
    pub labels: Vec<(String, String)>,
    pub direction: Direction,
    pub places: Vec<Place>,
    pub aligns: Vec<Align>,
    pub cycles: Vec<Cycle>,
    pub styles: Styles,
    /// Draw enzyme mechanisms (E + S -> C -> E + P) as catalysed reactions.
    pub collapse_complexes: bool,
}

struct Builder {
    m: Model,
    items: HashMap<String, Item>,
    errs: Vec<Diag>,
}

fn positive(v: &Value) -> Option<f64> {
    match v {
        Value::Num(n) if *n > 0.0 => Some(*n),
        _ => None,
    }
}

fn color(v: &Value) -> Option<String> {
    match v {
        Value::Color(c) => Some(c.clone()),
        Value::Word(w) => {
            let w = w.to_ascii_lowercase();
            (w == "none" || COLORS.contains(&w.as_str())).then_some(w)
        }
        _ => None,
    }
}

impl Builder {
    fn err(&mut self, pos: Pos, msg: impl Into<String>) {
        self.errs.push(Diag::new(pos, msg));
    }

    fn check_id(&mut self, n: &Name) {
        if RESERVED.contains(&n.text.as_str()) {
            self.err(n.pos, format!("'{}' is a reserved word in Antimony; choose another name", n.text));
        }
    }

    /// Species are declared by use.
    fn use_species(&mut self, n: &Name) -> usize {
        match self.items.get(&n.text) {
            Some(Item::Species(i)) => return *i,
            Some(Item::Reaction(_)) => self.err(n.pos, format!("'{}' is already the name of a reaction", n.text)),
            Some(Item::Compartment(_)) => {
                self.err(n.pos, format!("'{}' is already the name of a compartment", n.text))
            }
            Some(Item::Regulation(_)) => {
                self.err(n.pos, format!("'{}' is already the name of a regulation", n.text))
            }
            None => self.check_id(n),
        }
        let i = self.m.species.len();
        self.m.species.push(Species { id: n.text.clone(), label: n.text.clone(), compartment: None, main: false });
        self.items.entry(n.text.clone()).or_insert(Item::Species(i));
        i
    }

    fn parts(&mut self, terms: &[Term], main: bool) -> Vec<Part> {
        let mut out = Vec::new();
        for t in terms {
            let sp = self.use_species(&t.name);
            self.m.species[sp].main |= main;
            out.push(Part { sp, stoich: t.stoich.as_ref().map(|n| n.text.clone()), fixed: t.fixed });
        }
        out
    }

    fn find_species(&mut self, n: &Name) -> Option<usize> {
        match self.items.get(&n.text) {
            Some(Item::Species(i)) => return Some(*i),
            Some(_) => self.err(n.pos, format!("'{}' is not a species", n.text)),
            None => self.err(n.pos, format!("unknown species '{}'", n.text)),
        }
        None
    }

    /// Species for `align` and `cycle`: they must have one node in the main flow.
    fn find_main(&mut self, names: &[Name], what: &str) -> Vec<usize> {
        let mut out = Vec::new();
        for n in names {
            let Some(i) = self.find_species(n) else { continue };
            if !self.m.species[i].main {
                let msg = format!("'{}' is only a cofactor or regulator, so it cannot be used in '{what}'", n.text);
                self.err(n.pos, msg);
            } else if out.contains(&i) {
                self.err(n.pos, format!("'{}' is listed twice", n.text));
            } else {
                out.push(i);
            }
        }
        out
    }

    fn style(&mut self, props: &[Property]) -> Style {
        let mut st = Style::default();
        for p in props {
            let word = match &p.value {
                Value::Word(w) => w.as_str(),
                _ => "",
            };
            let (ok, want) = match p.key.text.as_str() {
                "fill" => {
                    st.fill = color(&p.value);
                    (st.fill.is_some(), "a color name, #RRGGBB or none")
                }
                "stroke" => {
                    st.stroke = color(&p.value);
                    (st.stroke.is_some(), "a color name, #RRGGBB or none")
                }
                "width" => {
                    st.width = positive(&p.value);
                    (st.width.is_some(), "a number greater than zero")
                }
                "font" => {
                    st.font = positive(&p.value);
                    (st.font.is_some(), "a font size greater than zero")
                }
                "shape" => {
                    st.shape = match word {
                        "rounded" => Some(Shape::Rounded),
                        "rect" => Some(Shape::Rect),
                        "ellipse" => Some(Shape::Ellipse),
                        "none" => Some(Shape::None),
                        _ => None,
                    };
                    (st.shape.is_some(), "rounded, rect, ellipse or none")
                }
                "arrow" => {
                    st.double_arrow = match word {
                        "single" => Some(false),
                        "double" => Some(true),
                        _ => None,
                    };
                    (st.double_arrow.is_some(), "single or double")
                }
                "route" => {
                    st.route = match word {
                        "straight" => Some(Route::Straight),
                        "curved" => Some(Route::Curved),
                        "direct" => Some(Route::Direct),
                        _ => None,
                    };
                    (st.route.is_some(), "straight, curved or direct")
                }
                "spread" => {
                    st.spread = positive(&p.value);
                    (st.spread.is_some(), "a distance greater than zero, in pixels (24 by default)")
                }
                "via" => {
                    st.via = match word {
                        "left" => Some(Side::Left),
                        "right" => Some(Side::Right),
                        "above" => Some(Side::Above),
                        "below" => Some(Side::Below),
                        _ => None,
                    };
                    (st.via.is_some(), "left, right, above or below")
                }
                other => {
                    let msg =
                        format!("unknown property '{other}' (use fill, stroke, width, shape, font, arrow, route, via or spread)");
                    self.err(p.key.pos, msg);
                    continue;
                }
            };
            if !ok {
                self.err(p.pos, format!("'{}' must be {want}", p.key.text));
            }
        }
        st
    }
}

impl Model {
    pub fn build(script: Script) -> Result<Model, Vec<Diag>> {
        let mut b = Builder { m: Model::default(), items: HashMap::new(), errs: vec![] };
        b.check_id(&script.name);
        b.m.name = script.name.text.clone();

        // Names that define something come first, so statement order is free.
        for s in &script.stmts {
            let (name, item) = match s {
                Stmt::Reaction(r) => {
                    b.m.reactions.push(Reaction {
                        id: r.name.text.clone(),
                        label: r.name.text.clone(),
                        reversible: r.reversible,
                        reactants: vec![],
                        products: vec![],
                        cof_in: vec![],
                        cof_out: vec![],
                        rate: r.rate.clone(),
                    });
                    (&r.name, Item::Reaction(b.m.reactions.len() - 1))
                }
                Stmt::Compartment { name, .. } => {
                    b.m.compartments.push(name.text.clone());
                    (name, Item::Compartment(b.m.compartments.len() - 1))
                }
                _ => continue,
            };
            b.check_id(name);
            if b.items.contains_key(&name.text) {
                b.err(name.pos, format!("'{}' is defined twice", name.text));
            } else {
                b.items.insert(name.text.clone(), item);
            }
        }
        let mut ri = 0;
        for s in &script.stmts {
            if let Stmt::Reaction(r) = s {
                let reactants = b.parts(&r.reactants, true);
                let products = b.parts(&r.products, true);
                let cof_in = b.parts(&r.cof_in, false);
                let cof_out = b.parts(&r.cof_out, false);
                let x = &mut b.m.reactions[ri];
                (x.reactants, x.products, x.cof_in, x.cof_out) = (reactants, products, cof_in, cof_out);
                ri += 1;
            }
        }
        for s in &script.stmts {
            if let Stmt::Regulation { name, species, activates, reaction } = s {
                if let Some(n) = name {
                    b.check_id(n);
                    if b.items.contains_key(&n.text) {
                        b.err(n.pos, format!("'{}' is defined twice", n.text));
                    } else {
                        b.items.insert(n.text.clone(), Item::Regulation(b.m.regulations.len()));
                    }
                }
                let sp = b.use_species(species);
                match b.items.get(&reaction.text).copied() {
                    Some(Item::Reaction(rxn)) => {
                        let name = name.as_ref().map(|n| n.text.clone());
                        b.m.regulations.push(Regulation { name, sp, rxn, activates: *activates });
                    }
                    _ => b.err(reaction.pos, format!("'{}' is not a reaction", reaction.text)),
                }
            }
        }

        // Everything else refers to names that now exist.
        let mut seen_dir = false;
        let mut comp = 0;
        let mut assigned = HashSet::new();
        let mut labeled = HashSet::new();
        let mut cycle_names = HashSet::new();
        for s in &script.stmts {
            match s {
                Stmt::Reaction(_) | Stmt::Regulation { .. } => {}
                Stmt::Function { text } => b.m.functions.push(text.clone()),
                Stmt::CollapseComplexes { .. } => b.m.collapse_complexes = true,
                Stmt::Label { name, text } => {
                    if !labeled.insert(name.text.clone()) {
                        b.err(name.pos, format!("'{}' already has a label", name.text));
                    }
                    match b.items.get(&name.text).copied() {
                        Some(Item::Species(i)) => b.m.species[i].label = text.clone(),
                        Some(Item::Reaction(i)) => b.m.reactions[i].label = text.clone(),
                        Some(Item::Compartment(_) | Item::Regulation(_)) => {}
                        None => b.err(name.pos, format!("unknown name '{}'", name.text)),
                    }
                    b.m.labels.push((name.text.clone(), text.clone()));
                }
                Stmt::Compartment { members, .. } => {
                    for n in members {
                        if let Some(i) = b.find_species(n) {
                            if b.m.species[i].compartment.is_some() {
                                b.err(n.pos, format!("'{}' is already in a compartment", n.text));
                            }
                            b.m.species[i].compartment = Some(comp);
                        }
                    }
                    comp += 1;
                }
                Stmt::Assign { name, value } => {
                    b.check_id(name);
                    if matches!(b.items.get(&name.text), Some(Item::Reaction(_))) {
                        b.err(name.pos, format!("'{}' is a reaction; write its rate after ';' instead", name.text));
                    }
                    if !assigned.insert(name.text.clone()) {
                        b.err(name.pos, format!("'{}' is assigned twice", name.text));
                    }
                    b.m.assigns.push((name.text.clone(), value.clone()));
                }
                Stmt::Direction { pos, dir } => {
                    if seen_dir {
                        b.err(*pos, "'direction' is given twice");
                    }
                    seen_dir = true;
                    b.m.direction = *dir;
                }
                Stmt::Place { name, how } => {
                    let sp = b.find_species(name);
                    let how = match how {
                        Placement::At(x, y) => Some(How::At(*x, *y)),
                        Placement::Relative { rel, target, by } => match b.items.get(&target.text).copied() {
                            Some(item @ (Item::Species(_) | Item::Reaction(_))) => {
                                Some(How::Relative { rel: *rel, target: item, by: *by })
                            }
                            _ => {
                                b.err(target.pos, format!("'{}' is not a species or reaction", target.text));
                                None
                            }
                        },
                    };
                    if let (Some(sp), Some(how)) = (sp, how) {
                        if let Some(line) = b.m.places.iter().find(|p| p.sp == sp).map(|p| p.pos.line) {
                            b.err(name.pos, format!("'{}' was already placed on line {line}", name.text));
                        }
                        b.m.places.push(Place { sp, how, pos: name.pos });
                    }
                }
                Stmt::Align { row, members } => {
                    let pos = members[0].pos;
                    let members = b.find_main(members, "align");
                    b.m.aligns.push(Align { row: *row, members, pos });
                }
                Stmt::Cycle { name, clockwise, members } => {
                    if !cycle_names.insert(name.text.clone()) {
                        b.err(name.pos, format!("cycle '{}' is defined twice", name.text));
                    }
                    let ids = b.find_main(members, "cycle");
                    if let Some(i) = ids.iter().find(|i| b.m.cycles.iter().any(|c| c.members.contains(i))) {
                        let id = b.m.species[*i].id.clone();
                        b.err(name.pos, format!("'{id}' is already in another cycle"));
                    }
                    b.m.cycles.push(Cycle { clockwise: *clockwise, members: ids });
                }
                Stmt::Style { target, props } => {
                    let st = b.style(props);
                    let item = b.items.get(&target.text).copied();
                    // `route: direct` and `via` only make sense for regulation lines.
                    let for_regulations = matches!(item, Some(Item::Regulation(_)))
                        || (item.is_none() && target.text == "regulations");
                    if !for_regulations {
                        if st.route == Some(Route::Direct) {
                            b.err(target.pos, "'route: direct' applies to regulations: name one (n: A -o R) or use 'regulations'");
                        }
                        if st.via.is_some() {
                            b.err(target.pos, "'via' applies to regulations: name one (n: A -o R) or use 'regulations'");
                        }
                    }
                    let for_reactions = matches!(item, Some(Item::Reaction(_)))
                        || (item.is_none() && target.text == "reactions");
                    if st.spread.is_some() && !for_reactions {
                        b.err(target.pos, "'spread' applies to reactions: it sets how far their cofactors sit from the middle");
                    }
                    let styles = &mut b.m.styles;
                    let slot = match (target.text.as_str(), item) {
                        (_, Some(Item::Species(i))) => styles.by_species.entry(i).or_default(),
                        (_, Some(Item::Reaction(i))) => styles.by_reaction.entry(i).or_default(),
                        (_, Some(Item::Regulation(i))) => styles.by_regulation.entry(i).or_default(),
                        ("species", _) => &mut styles.species,
                        ("reactions", _) => &mut styles.reactions,
                        ("cofactors", _) => &mut styles.cofactors,
                        ("regulations", _) => &mut styles.regulations,
                        _ => {
                            b.err(target.pos, format!("'{}' is not a species, reaction or named regulation", target.text));
                            continue;
                        }
                    };
                    *slot = st.over(slot);
                }
            }
        }

        // Two statements must not both decide where a species goes.
        let in_cycle = |m: &Model, i: usize| m.cycles.iter().any(|c| c.members.contains(&i));
        for p in b.m.places.clone() {
            let in_align = b.m.aligns.iter().any(|a| a.members.contains(&p.sp));
            if in_align || in_cycle(&b.m, p.sp) {
                let id = b.m.species[p.sp].id.clone();
                let what = if in_align { "align" } else { "cycle" };
                b.err(p.pos, format!("'{id}' is positioned by both 'place' and '{what}'"));
            }
        }
        for a in b.m.aligns.clone() {
            if let Some(&i) = a.members.iter().find(|i| in_cycle(&b.m, **i)) {
                let id = b.m.species[i].id.clone();
                b.err(a.pos, format!("'{id}' is positioned by both 'align' and 'cycle'"));
            }
        }
        if b.m.reactions.is_empty() && b.errs.is_empty() {
            b.err(script.name.pos, "the pathway has no reactions");
        }
        if b.errs.is_empty() {
            Ok(b.m)
        } else {
            b.errs.sort_by_key(|e| (e.line, e.col));
            Err(b.errs)
        }
    }
}

/// SVG/CSS color names.
const COLORS: &[&str] = &[
    "aliceblue", "antiquewhite", "aqua", "aquamarine", "azure", "beige", "bisque", "black",
    "blanchedalmond", "blue", "blueviolet", "brown", "burlywood", "cadetblue", "chartreuse", "chocolate",
    "coral", "cornflowerblue", "cornsilk", "crimson", "cyan", "darkblue", "darkcyan", "darkgoldenrod",
    "darkgray", "darkgreen", "darkgrey", "darkkhaki", "darkmagenta", "darkolivegreen", "darkorange",
    "darkorchid", "darkred", "darksalmon", "darkseagreen", "darkslateblue", "darkslategray",
    "darkslategrey", "darkturquoise", "darkviolet", "deeppink", "deepskyblue", "dimgray", "dimgrey",
    "dodgerblue", "firebrick", "floralwhite", "forestgreen", "fuchsia", "gainsboro", "ghostwhite", "gold",
    "goldenrod", "gray", "green", "greenyellow", "grey", "honeydew", "hotpink", "indianred", "indigo",
    "ivory", "khaki", "lavender", "lavenderblush", "lawngreen", "lemonchiffon", "lightblue", "lightcoral",
    "lightcyan", "lightgoldenrodyellow", "lightgray", "lightgreen", "lightgrey", "lightpink",
    "lightsalmon", "lightseagreen", "lightskyblue", "lightslategray", "lightslategrey", "lightsteelblue",
    "lightyellow", "lime", "limegreen", "linen", "magenta", "maroon", "mediumaquamarine", "mediumblue",
    "mediumorchid", "mediumpurple", "mediumseagreen", "mediumslateblue", "mediumspringgreen",
    "mediumturquoise", "mediumvioletred", "midnightblue", "mintcream", "mistyrose", "moccasin",
    "navajowhite", "navy", "oldlace", "olive", "olivedrab", "orange", "orangered", "orchid",
    "palegoldenrod", "palegreen", "paleturquoise", "palevioletred", "papayawhip", "peachpuff", "peru",
    "pink", "plum", "powderblue", "purple", "rebeccapurple", "red", "rosybrown", "royalblue",
    "saddlebrown", "salmon", "sandybrown", "seagreen", "seashell", "sienna", "silver", "skyblue",
    "slateblue", "slategray", "slategrey", "snow", "springgreen", "steelblue", "tan", "teal", "thistle",
    "tomato", "turquoise", "violet", "wheat", "white", "whitesmoke", "yellow", "yellowgreen",
];
