//! Antimony in, a PathwaySketch script out.
//!
//! Reactions, regulation, species, compartments, values and display names are
//! carried over. Statements with no counterpart (rules, events, functions and
//! so on) are kept in the script as comments, and annotations are dropped.
//! The script can then be edited, or drawn as it is.

use crate::ast::Pos;
use crate::model::RESERVED;
use crate::Diag;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt::Write;

/// Species taken as cofactors unless the caller gives a list. Names are
/// compared without case, and a compartment suffix such as `_c` is ignored.
pub const DEFAULT_COFACTORS: &[&str] = &[
    "atp", "adp", "amp", "gtp", "gdp", "gmp", "utp", "udp", "ump", "ctp", "cdp", "cmp", "itp", "idp",
    "nad", "nadh", "nadp", "nadph", "fad", "fadh2", "fmn", "fmnh2", "coa", "pi", "ppi", "h2o", "h",
    "co2", "o2", "nh3", "nh4", "hco3", "h2o2", "q", "qh2", "q8", "q8h2",
];

pub struct Options {
    /// Name for the pathway when the model has none, e.g. the file name.
    pub name: String,
    /// Cofactor names; None means `DEFAULT_COFACTORS`.
    pub cofactors: Option<Vec<String>>,
    /// Label species and compartments with their display names (`is "..."`).
    pub labels: bool,
    /// Where the model came from, for the header comment.
    pub source: String,
}

impl Default for Options {
    fn default() -> Self {
        Options { name: "Imported".into(), cofactors: None, labels: true, source: String::new() }
    }
}

fn normalize(name: &str) -> String {
    let mut n = name.to_ascii_lowercase();
    if let Some(rest) = n.strip_prefix("m_") {
        n = rest.to_string();
    }
    let b = n.as_bytes();
    if b.len() > 2 && b[b.len() - 2] == b'_' && b[b.len() - 1].is_ascii_lowercase() {
        n.truncate(n.len() - 2);
    }
    n
}

// ---------------------------------------------------------------- statements

/// One statement: the text between semicolons or line ends.
#[derive(Debug, Clone)]
struct Seg {
    text: String,
    /// Ended with ';' rather than the end of the line.
    semi: bool,
    /// The next statement starts on the same line.
    more: bool,
}

/// Blank out comments, keeping line and column numbers.
fn strip_comments(src: &str) -> String {
    let c: Vec<char> = src.chars().collect();
    let mut out = String::with_capacity(src.len());
    let (mut i, mut in_str) = (0, false);
    while i < c.len() {
        let next = c.get(i + 1).copied();
        if in_str {
            in_str = c[i] != '"';
            out.push(c[i]);
            i += 1;
        } else if c[i] == '`' && c.get(i + 1) == Some(&'`') && c.get(i + 2) == Some(&'`') {
            // A notes string: ```...``` over several lines. It becomes "".
            out.push_str("\"\"");
            i += 3;
            while i < c.len() && !(c[i] == '`' && c.get(i + 1) == Some(&'`') && c.get(i + 2) == Some(&'`')) {
                if c[i] == '\n' {
                    out.push('\n');
                }
                i += 1;
            }
            i += 3;
        } else if c[i] == '"' {
            in_str = true;
            out.push('"');
            i += 1;
        } else if c[i] == '/' && next == Some('*') {
            while i < c.len() && !(c[i] == '*' && c.get(i + 1) == Some(&'/')) {
                out.push(if c[i] == '\n' { '\n' } else { ' ' });
                i += 1;
            }
            out.push_str("  ");
            i += 2;
        } else if (c[i] == '/' && next == Some('/')) || c[i] == '#' {
            while i < c.len() && c[i] != '\n' {
                out.push(' ');
                i += 1;
            }
        } else {
            out.push(c[i]);
            i += 1;
        }
    }
    out
}

fn segments(src: &str) -> Vec<Seg> {
    let mut out = Vec::new();
    for line in strip_comments(src).lines() {
        let chars: Vec<char> = line.chars().collect();
        let mut pieces: Vec<Seg> = Vec::new();
        let (mut start, mut in_str) = (0, false);
        for i in 0..=chars.len() {
            let end = i == chars.len();
            if !end && chars[i] == '"' {
                in_str = !in_str;
            }
            if end || (chars[i] == ';' && !in_str) {
                let raw: String = chars[start..i].iter().collect();
                let text = raw.trim().to_string();
                pieces.push(Seg { text, semi: !end, more: false });
                start = i + 1;
            }
        }
        // A line that ends with ';' leaves an empty last piece.
        if pieces.len() > 1 && pieces.last().unwrap().text.is_empty() {
            pieces.pop();
        }
        let n = pieces.len();
        pieces.iter_mut().take(n - 1).for_each(|s| s.more = true);
        if !(n == 1 && pieces[0].text.is_empty()) {
            out.extend(pieces);
        }
    }
    out
}

// -------------------------------------------------------------------- tokens

#[derive(Debug, Clone, PartialEq)]
enum T {
    Id(String),
    Num(String),
    Str(String),
    Sym(&'static str),
    Other(char),
}

/// Tokens with their char offsets, so expressions can be cut out as written.
fn tokens(s: &str) -> Vec<(T, usize, usize)> {
    const SYMS: [&str; 15] = ["->", "=>", "-|", "-o", "-(", ":=", ":", "=", "+", "$", ",", "(", ")", "'", "."];
    let c: Vec<char> = s.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < c.len() {
        let start = i;
        if c[i].is_whitespace() {
            i += 1;
            continue;
        }
        if c[i].is_ascii_alphabetic() || c[i] == '_' {
            while i < c.len() && (c[i].is_ascii_alphanumeric() || c[i] == '_') {
                i += 1;
            }
            out.push((T::Id(c[start..i].iter().collect()), start, i));
            continue;
        }
        if c[i].is_ascii_digit() || (c[i] == '.' && c.get(i + 1).is_some_and(|d| d.is_ascii_digit())) {
            while i < c.len() && (c[i].is_ascii_digit() || c[i] == '.') {
                i += 1;
            }
            if i < c.len() && matches!(c[i], 'e' | 'E') {
                let j = i + 1 + usize::from(matches!(c.get(i + 1), Some('+' | '-')));
                if c.get(j).is_some_and(|d| d.is_ascii_digit()) {
                    i = j;
                    while i < c.len() && c[i].is_ascii_digit() {
                        i += 1;
                    }
                }
            }
            out.push((T::Num(c[start..i].iter().collect()), start, i));
            continue;
        }
        if c[i] == '"' {
            let end = c[i + 1..].iter().position(|ch| *ch == '"').map_or(c.len(), |n| i + 1 + n);
            out.push((T::Str(c[i + 1..end].iter().collect()), start, (end + 1).min(c.len())));
            i = end + 1;
            continue;
        }
        if let Some(sym) = SYMS.iter().find(|sym| sym.chars().enumerate().all(|(k, ch)| c.get(i + k) == Some(&ch))) {
            i += sym.len();
            out.push((T::Sym(sym), start, i));
            continue;
        }
        out.push((T::Other(c[i]), start, i + 1));
        i += 1;
    }
    out
}

struct Cursor<'a> {
    t: &'a [(T, usize, usize)],
    i: usize,
}

impl Cursor<'_> {
    fn peek(&self) -> Option<&T> {
        self.t.get(self.i).map(|t| &t.0)
    }
    fn sym(&mut self, s: &str) -> bool {
        let yes = matches!(self.peek(), Some(T::Sym(x)) if *x == s);
        self.i += usize::from(yes);
        yes
    }
    fn word(&mut self, w: &str) -> bool {
        let yes = matches!(self.peek(), Some(T::Id(x)) if x == w);
        self.i += usize::from(yes);
        yes
    }
    fn id(&mut self) -> Option<String> {
        if let Some(T::Id(x)) = self.peek() {
            let x = x.clone();
            self.i += 1;
            return Some(x);
        }
        None
    }
    fn done(&self) -> bool {
        self.i == self.t.len()
    }
}

// ---------------------------------------------------------------- the model

#[derive(Debug, Clone)]
struct Term {
    stoich: Option<String>,
    fixed: bool,
    sp: String,
}

#[derive(Debug, Clone)]
struct Reaction {
    name: String,
    reversible: bool,
    left: Vec<Term>,
    right: Vec<Term>,
    rate: Option<String>,
}

#[derive(Default)]
struct Antimony {
    name: Option<String>,
    reactions: Vec<Reaction>,
    /// (species, kind, reaction) with kind "-|", "-o" or "-(".
    interactions: Vec<(Option<String>, String, &'static str, String)>,
    species: BTreeSet<String>,
    fixed: HashSet<String>,
    compartments: Vec<String>,
    inside: HashMap<String, String>,
    assigns: Vec<(String, String)>,
    labels: Vec<(String, String)>,
    /// Function definitions, as written.
    functions: Vec<String>,
    /// Statements with no counterpart, as written.
    kept: Vec<String>,
    dropped: usize,
    anonymous: usize,
}

fn side(c: &mut Cursor) -> Option<Vec<Term>> {
    let mut v = Vec::new();
    loop {
        let stoich = match c.peek() {
            Some(T::Num(n)) => {
                let n = n.clone();
                c.i += 1;
                Some(n)
            }
            _ => None,
        };
        let fixed = c.sym("$");
        match c.id() {
            Some(sp) => v.push(Term { stoich, fixed, sp }),
            None if v.is_empty() && stoich.is_none() && !fixed => return Some(v),
            None => return None,
        }
        if !c.sym("+") {
            return Some(v);
        }
    }
}

/// The start of a declaration: modifiers, then `species` or `compartment`.
/// `const a, b` and `ext S` only say what is fixed.
fn declaration(c: &mut Cursor) -> Option<&'static str> {
    const MODS: [&str; 4] = ["const", "var", "substanceOnly", "ext"];
    let mut mods = Vec::new();
    while let Some(m) = MODS.into_iter().find(|m| matches!(c.peek(), Some(T::Id(x)) if x == m)) {
        c.i += 1;
        mods.push(m);
    }
    if c.word("species") {
        Some("species")
    } else if c.word("compartment") {
        Some("compartment")
    } else if !mods.is_empty() && matches!(c.peek(), Some(T::Id(_))) {
        Some(if mods.contains(&"const") || mods.contains(&"ext") { "fixed" } else { "var" })
    } else {
        None
    }
}

impl Antimony {
    fn next_name(&mut self) -> String {
        let n = format!("_J{}", self.anonymous);
        self.anonymous += 1;
        n
    }

    fn keep(&mut self, s: &Seg) {
        if !s.text.is_empty() {
            self.kept.push(s.text.clone());
        }
    }

    /// Returns true if the statement was a reaction that takes a rate law.
    fn statement(&mut self, s: &Seg) -> bool {
        let toks = tokens(&s.text);
        let cut = |a: usize, b: usize| -> String { s.text.chars().skip(a).take(b - a).collect::<String>().trim().to_string() };
        let mut c = Cursor { t: &toks, i: 0 };
        // Optional `name:` in front.
        let mut label = None;
        if matches!(toks.get(1), Some((T::Sym(":"), ..))) {
            if let Some((T::Id(n), ..)) = toks.first() {
                label = Some(n.clone());
                c.i = 2;
            }
        }
        let body = c.i;

        // Reaction.
        if let Some(left) = side(&mut c) {
            let rev = if c.sym("->") { Some(true) } else if c.sym("=>") { Some(false) } else { None };
            if let Some(reversible) = rev {
                if let Some(right) = side(&mut c) {
                    if c.done() && !(left.is_empty() && right.is_empty()) {
                        let name = label.clone().unwrap_or_else(|| self.next_name());
                        for t in left.iter().chain(&right) {
                            self.species.insert(t.sp.clone());
                            if t.fixed {
                                self.fixed.insert(t.sp.clone());
                            }
                        }
                        self.reactions.push(Reaction { name, reversible, left, right, rate: None });
                        return true;
                    }
                }
            }
        }

        // Interaction.
        c.i = body;
        if let (Some(a), Some(kind)) = (c.id(), ["-|", "-o", "-("].into_iter().find(|k| c.sym(k))) {
            if let Some(b) = c.id() {
                if c.done() {
                    if label.is_none() {
                        self.anonymous += 1;
                    }
                    self.interactions.push((label.clone(), a, kind, b));
                    return false;
                }
            }
        }
        if label.is_some() {
            // Events and other named statements.
            self.keep(s);
            return false;
        }

        // Declarations.
        c.i = 0;
        if let Some(kind) = declaration(&mut c) {
            let items_from = c.i;
            // Split the rest at top-level commas.
            let mut items: Vec<(usize, usize)> = Vec::new();
            let (mut depth, mut start) = (0i32, items_from);
            for k in items_from..=toks.len() {
                match toks.get(k).map(|t| &t.0) {
                    Some(T::Sym("(")) => depth += 1,
                    Some(T::Sym(")")) => depth -= 1,
                    Some(T::Sym(",")) if depth == 0 => {
                        items.push((start, k));
                        start = k + 1;
                    }
                    None => items.push((start, k)),
                    _ => {}
                }
            }
            for (a, b) in items {
                let mut d = Cursor { t: &toks[a..b], i: 0 };
                let fixed = d.sym("$");
                let Some(name) = d.id() else { continue };
                let place = if d.word("in") { d.id() } else { None };
                let value = if d.sym("=") && d.i < b - a { Some(cut(toks[a + d.i].1, toks[b - 1].2)) } else { None };
                match kind {
                    "species" => {
                        self.species.insert(name.clone());
                    }
                    "compartment" if !self.compartments.contains(&name) => self.compartments.push(name.clone()),
                    _ => {}
                }
                if fixed || kind == "fixed" {
                    self.fixed.insert(name.clone());
                }
                if let Some(p) = place {
                    self.inside.insert(name.clone(), p);
                }
                if let Some(v) = value {
                    self.assigns.push((name, v));
                }
            }
            return false;
        }

        // `x is "label"`, `x in c`, `x = value`.
        c.i = 0;
        let first = c.id();
        match (first, toks.get(1).map(|t| &t.0), toks.get(2).map(|t| &t.0)) {
            (Some(x), Some(T::Id(w)), Some(T::Str(text))) if w == "is" && toks.len() == 3 => {
                self.labels.push((x, text.clone()));
                return false;
            }
            (Some(x), Some(T::Id(w)), Some(T::Id(place))) if w == "in" && toks.len() == 3 => {
                self.inside.insert(x, place.clone());
                return false;
            }
            (Some(x), Some(T::Sym("=")), Some(_)) => {
                self.assigns.push((x, cut(toks[2].1, toks[toks.len() - 1].2)));
                return false;
            }
            _ => {}
        }

        // Annotations are dropped; anything else is kept as a comment.
        let annotation = match (toks.first().map(|t| &t.0), toks.get(1).map(|t| &t.0), toks.get(2).map(|t| &t.0)) {
            (Some(T::Id(w)), ..) if w == "unit" || w == "import" => true,
            (Some(T::Str(_)), ..) => true,
            // Credits and links such as `model creator1.givenName "Ann"`: a string, no assignment.
            _ if toks.iter().any(|t| matches!(t.0, T::Str(_)))
                && !toks.iter().any(|t| matches!(t.0, T::Sym("=") | T::Sym(":="))) => true,
            (Some(T::Id(_)), Some(T::Sym(".")), Some(T::Id(w))) if w == "sboTerm" || w == "notes" => true,
            (Some(T::Id(_)), Some(T::Id(_)), Some(T::Str(_))) => true,
            (Some(T::Id(_)), Some(T::Id(w)), _) if w == "has" => true,
            _ => false,
        };
        if annotation {
            self.dropped += 1;
        } else {
            self.keep(s);
        }
        false
    }
}

/// Picks the main model and reads it.
fn read(src: &str) -> Antimony {
    let segs = segments(src);
    // Find blocks: (kind, name, first statement, last statement), `end` excluded.
    let mut models: Vec<(String, bool, usize, usize)> = Vec::new();
    let mut outside: Vec<usize> = Vec::new();
    let mut functions = Vec::new();
    let mut i = 0;
    while i < segs.len() {
        let toks = tokens(&segs[i].text);
        let head = match toks.first() {
            Some((T::Id(w), ..)) => w.as_str(),
            _ => "",
        };
        if ["model", "module", "function"].contains(&head) {
            let star = matches!(toks.get(1), Some((T::Other('*'), ..)));
            let name = toks.iter().skip(1).find_map(|t| if let T::Id(n) = &t.0 { Some(n.clone()) } else { None });
            let mut j = i + 1;
            while j < segs.len() && segs[j].text != "end" {
                j += 1;
            }
            if head == "function" {
                let body: Vec<String> = segs[i + 1..j.min(segs.len())].iter().map(|s| format!("  {}", s.text)).collect();
                functions.push(format!("{}\n{}\nend", segs[i].text, body.join("\n")));
            } else {
                models.push((name.unwrap_or_default(), star, i + 1, j));
            }
            i = j + 1;
            continue;
        }
        outside.push(i);
        i += 1;
    }
    let mut a = Antimony { functions, ..Antimony::default() };
    let range: Vec<usize> = match models.iter().find(|m| m.1).or(models.last()) {
        Some(m) => {
            a.name = Some(m.0.clone()).filter(|n| !n.is_empty());
            (m.2..m.3).collect()
        }
        None => outside,
    };
    let mut k = 0;
    while k < range.len() {
        let s = &segs[range[k]];
        if a.statement(s) && s.semi && s.more {
            // The next piece on the same line is the rate law, possibly empty.
            if let Some(&n) = range.get(k + 1) {
                let rate = segs[n].text.clone();
                a.reactions.last_mut().unwrap().rate = Some(rate).filter(|r| !r.is_empty());
                k += 1;
            }
        }
        k += 1;
    }
    a
}

// ---------------------------------------------------------------- the script

/// Main species and cofactors of one side. A side keeps its cofactors in the
/// main flow if it would otherwise be empty.
fn split<'a>(side: &'a [Term], is_cof: &dyn Fn(&str) -> bool) -> (Vec<&'a Term>, Vec<&'a Term>) {
    let (cof, main): (Vec<&Term>, Vec<&Term>) = side.iter().partition(|t| is_cof(&t.sp));
    if main.is_empty() { (side.iter().collect(), vec![]) } else { (main, cof) }
}

/// Each name in a rate law, in order of first use, with how it acts on the rate:
/// Some(true) if it never appears under a division (an activator, as a kinase
/// does), Some(false) if it only appears in a denominator (an inhibitor, as in
/// 1 + (I/Ki)^n), None if both.
fn polarity(expr: &str) -> Vec<(String, Option<bool>)> {
    let mut inverted = vec![false]; // per bracket depth
    let mut divide = false;
    let mut seen: Vec<(String, bool, bool)> = Vec::new(); // name, upright, inverted
    for (t, ..) in tokens(expr) {
        let here = *inverted.last().unwrap_or(&false);
        match t {
            T::Sym("(") => {
                inverted.push(here != divide);
                divide = false;
            }
            T::Sym(")") => {
                if inverted.len() > 1 {
                    inverted.pop();
                }
                divide = false;
            }
            T::Other('/') => divide = true,
            T::Id(x) => {
                let flip = here != divide;
                divide = false;
                match seen.iter_mut().find(|s| s.0 == x) {
                    Some(s) => {
                        s.1 |= !flip;
                        s.2 |= flip;
                    }
                    None => seen.push((x, !flip, flip)),
                }
            }
            _ => divide = false,
        }
    }
    seen.into_iter()
        .map(|(x, up, down)| {
            let sign = match (up, down) {
                (true, false) => Some(true),
                (false, true) => Some(false),
                _ => None,
            };
            (x, sign)
        })
        .collect()
}

fn valid_id(s: &str) -> String {
    let mut n: String = s.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    if n.is_empty() || n.starts_with(|c: char| c.is_ascii_digit()) {
        n.insert(0, '_');
    }
    if RESERVED.contains(&n.as_str()) {
        n.push('_');
    }
    n
}

pub fn translate(src: &str, opts: &Options) -> Result<String, Vec<Diag>> {
    let a = read(src);
    if a.reactions.is_empty() {
        return Err(vec![Diag::new(Pos { line: 1, col: 1 }, "no reactions found in the Antimony model")]);
    }
    let names: HashSet<String> = match &opts.cofactors {
        Some(list) => list.iter().map(|n| normalize(n)).collect(),
        None => DEFAULT_COFACTORS.iter().map(|n| n.to_string()).collect(),
    };
    let is_cof = |sp: &str| names.contains(&normalize(sp));
    let reaction_ids: HashSet<&str> = a.reactions.iter().map(|r| r.name.as_str()).collect();

    // Regulators must be species, and their targets reactions.
    let mut regulation = Vec::new();
    let mut regulators: Vec<&str> = Vec::new();
    let mut not_drawn = Vec::new();
    for (name, s, kind, r) in &a.interactions {
        let prefix = name.as_ref().map(|n| format!("{n}: ")).unwrap_or_default();
        let line = format!("{prefix}{s} {kind} {r}");
        if *kind == "-(" || !reaction_ids.contains(r.as_str()) || !a.species.contains(s) {
            not_drawn.push(line);
        } else {
            regulation.push(line);
            regulators.push(s.as_str());
        }
    }
    // A species in a rate law that takes no part in the reaction regulates it.
    // Where it appears says how; if that is unclear it is left as a comment.
    let mut inferred: Vec<String> = Vec::new();
    let mut unclear: Vec<String> = Vec::new();
    for r in &a.reactions {
        let Some(rate) = &r.rate else { continue };
        let parts: HashSet<&str> = r.left.iter().chain(&r.right).map(|t| t.sp.as_str()).collect();
        let given = |x: &str| {
            a.interactions.iter().any(|(_, s, _, target)| s == x && *target == r.name)
        };
        for (x, sign) in polarity(rate) {
            if !a.species.contains(&x) || parts.contains(x.as_str()) || given(&x) {
                continue;
            }
            match sign {
                Some(true) => inferred.push(format!("{x} -o {}", r.name)),
                Some(false) => inferred.push(format!("{x} -| {}", r.name)),
                None => unclear.push(format!("{x} -o {}    (or -|)", r.name)),
            }
        }
    }
    let used: BTreeSet<&str> = a
        .reactions
        .iter()
        .flat_map(|r| r.left.iter().chain(&r.right).map(|t| t.sp.as_str()))
        .chain(regulators.iter().copied())
        .chain(inferred.iter().map(|l| l.split(' ').next().unwrap()))
        .collect();
    let unused: Vec<&String> = a.species.iter().filter(|s| !used.contains(s.as_str())).collect();

    let mut o = String::new();
    let mut cofactors_seen = BTreeSet::new();
    let source = if opts.source.is_empty() { String::new() } else { format!(" from {}", opts.source) };
    let _ = writeln!(o, "// Imported{source} by pathwaysketch {}.", env!("CARGO_PKG_VERSION"));
    let header_at = o.len();
    let name = valid_id(a.name.as_deref().unwrap_or(&opts.name));
    let _ = writeln!(o, "pathway {name}");
    for f in &a.functions {
        let _ = writeln!(o, "  {}\n", f.replace('\n', "\n  "));
    }

    let term = |t: &Term| {
        let fixed = t.fixed || a.fixed.contains(&t.sp);
        let n = t.stoich.as_ref().map(|s| format!("{s} ")).unwrap_or_default();
        format!("{n}{}{}", if fixed { "$" } else { "" }, t.sp)
    };
    let join = |v: &[&Term]| v.iter().map(|t| term(t)).collect::<Vec<_>>().join(" + ");
    for r in &a.reactions {
        let ((lm, lc), (rm, rc)) = (split(&r.left, &is_cof), split(&r.right, &is_cof));
        lc.iter().chain(&rc).for_each(|t| {
            cofactors_seen.insert(t.sp.clone());
        });
        let arrow = if r.reversible { "->" } else { "=>" };
        let spaced = |parts: &[&str]| parts.iter().filter(|p| !p.is_empty()).copied().collect::<Vec<_>>().join(" ");
        let mut line = format!("{}: {}", r.name, spaced(&[&join(&lm), arrow, &join(&rm)]));
        if !lc.is_empty() || !rc.is_empty() {
            let _ = write!(line, " [{}]", spaced(&[&join(&lc), arrow, &join(&rc)]));
        }
        if let Some(rate) = &r.rate {
            let _ = write!(line, "; {rate}");
        }
        let _ = writeln!(o, "  {line}");
    }
    if !regulation.is_empty() || !inferred.is_empty() {
        o.push('\n');
        regulation.iter().for_each(|l| {
            let _ = writeln!(o, "  {l}");
        });
        let width = inferred.iter().map(|l| l.len()).max().unwrap_or(0);
        inferred.iter().for_each(|l| {
            let _ = writeln!(o, "  {l:width$}    // from the rate law");
        });
    }
    let members = |c: &str| -> Vec<&str> {
        used.iter().copied().filter(|s| a.inside.get(*s).is_some_and(|p| p == c)).collect()
    };
    if !a.compartments.is_empty() {
        o.push('\n');
        for c in &a.compartments {
            let m = members(c);
            if m.is_empty() {
                let _ = writeln!(o, "  compartment {c}");
            } else {
                let _ = writeln!(o, "  compartment {c} {{ {} }}", m.join(", "));
            }
        }
    }
    // Values for anything still in the model; not for species that are not drawn.
    let skip: HashSet<&str> = unused.iter().map(|s| s.as_str()).chain(reaction_ids.iter().copied()).collect();
    let mut seen = HashSet::new();
    let assigns: Vec<_> =
        a.assigns.iter().rev().filter(|(n, _)| !skip.contains(n.as_str()) && seen.insert(n.clone())).collect();
    if !assigns.is_empty() {
        o.push('\n');
        for (n, v) in assigns.into_iter().rev() {
            let _ = writeln!(o, "  {n} = {v}");
        }
    }
    // Reaction display names are often whole sentences; the ids read better in a figure.
    let known: HashSet<&str> = used.iter().copied().chain(a.compartments.iter().map(|c| c.as_str())).collect();
    let mut labeled = HashSet::new();
    let labels: Vec<_> = a
        .labels
        .iter()
        .filter(|(n, t)| opts.labels && known.contains(n.as_str()) && t != n && !t.contains('"') && labeled.insert(n.clone()))
        .collect();
    if !labels.is_empty() {
        o.push('\n');
        for (n, t) in labels {
            let _ = writeln!(o, "  {n} is \"{t}\"");
        }
    }

    // Notes for the reader, as comments.
    let mut notes = String::new();
    let mut note = |title: &str, lines: &[String]| {
        if !lines.is_empty() {
            let _ = writeln!(notes, "\n  // {title}");
            for l in lines {
                let _ = writeln!(notes, "  //   {l}");
            }
        }
    };
    note("These species appear in a rate law in a way that does not say whether they activate or inhibit. Uncomment to draw:", &unclear);
    note("Interactions not drawn (unknown kind, or not species -> reaction):", &not_drawn);
    note("Species in no reaction, so not drawn:", &unused.iter().map(|s| s.to_string()).collect::<Vec<_>>());
    note("Not translated (kept here so nothing is lost silently):", &a.kept);
    o.push_str(&notes);
    o.push_str("end\n");

    let mut header = String::new();
    if !cofactors_seen.is_empty() {
        let list: Vec<&str> = cofactors_seen.iter().map(|s| s.as_str()).collect();
        let _ = writeln!(header, "// Drawn as cofactors, in [...]: {}.", list.join(", "));
    }
    if a.dropped > 0 {
        let _ = writeln!(header, "// {} annotation statements (units, SBO terms, links) were left out.", a.dropped);
    }
    o.insert_str(header_at, &header);

    // Enzyme mechanisms written step by step (E + S -> ES -> E + P) are drawn as
    // one catalysed reaction each. This only changes the drawing.
    if let Ok(model) = crate::compile(&o) {
        let n = crate::collapse::find(&model).len();
        if n > 0 {
            let at = o.find(&format!("pathway {name}\n")).map(|i| i + format!("pathway {name}\n").len()).unwrap_or(0);
            let line = format!(
                "  // {n} enzyme mechanisms (E + S -> ES -> E + P) are drawn as catalysed reactions,\n  // without their complexes. Delete the next line to draw every step.\n  collapse complexes\n\n"
            );
            o.insert_str(at, &line);
        }
    }

    // The script must be valid; report the first problem as an import error.
    if let Err(errs) = crate::compile(&o) {
        let lines: Vec<&str> = o.lines().collect();
        let msgs = errs.iter().map(|e| {
            let text = lines.get(e.line - 1).copied().unwrap_or("").trim();
            Diag { line: e.line, col: e.col, msg: format!("the translated script is not valid ({}) in: {text}", e.msg) }
        });
        return Err(msgs.collect());
    }
    Ok(o)
}
