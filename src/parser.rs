//! Recursive-descent parser. One statement per line, so an error on one line
//! does not stop the others from being checked.

use crate::ast::*;
use crate::lexer::{lex_line, Tok};
use crate::Diag;

struct Line {
    toks: Vec<(Tok, Pos)>,
    i: usize,
    end: Pos,
}

type R<T> = Result<T, Diag>;

fn describe(t: Option<&Tok>) -> String {
    match t {
        None => "end of line".into(),
        Some(Tok::Id(s) | Tok::Num(s, _) | Tok::Color(s)) => format!("'{s}'"),
        Some(Tok::Str(s)) => format!("\"{s}\""),
        Some(Tok::Sym(s)) => format!("'{s}'"),
        Some(Tok::Rest(_)) => "';'".into(),
    }
}

impl Line {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.i).map(|t| &t.0)
    }
    fn peek2(&self) -> Option<&Tok> {
        self.toks.get(self.i + 1).map(|t| &t.0)
    }
    fn pos(&self) -> Pos {
        self.toks.get(self.i).map_or(self.end, |t| t.1)
    }
    fn expected<T>(&self, what: &str) -> R<T> {
        Err(Diag::new(self.pos(), format!("expected {what}, found {}", describe(self.peek()))))
    }
    /// Is the token `k` places ahead a regulation arrow? Some(true) for `-o`.
    fn op_at(&self, k: usize) -> Option<bool> {
        match self.toks.get(self.i + k).map(|t| &t.0) {
            Some(Tok::Sym(op @ ("-|" | "-o"))) => Some(*op == "-o"),
            _ => None,
        }
    }
    fn is(&self, sym: &str) -> bool {
        matches!(self.peek(), Some(Tok::Sym(s)) if *s == sym)
    }
    fn accept(&mut self, sym: &str) -> bool {
        let yes = self.is(sym);
        self.i += usize::from(yes);
        yes
    }
    fn expect(&mut self, sym: &str) -> R<()> {
        if self.accept(sym) { Ok(()) } else { self.expected(&format!("'{sym}'")) }
    }
    fn accept_word(&mut self, w: &str) -> bool {
        let yes = matches!(self.peek(), Some(Tok::Id(s)) if s == w);
        self.i += usize::from(yes);
        yes
    }
    fn name(&mut self, what: &str) -> R<Name> {
        if let Some(Tok::Id(s)) = self.peek() {
            let n = Name { text: s.clone(), pos: self.pos() };
            self.i += 1;
            return Ok(n);
        }
        self.expected(what)
    }
    fn number(&mut self) -> R<Num> {
        if let Some(Tok::Num(t, v)) = self.peek() {
            let n = Num { text: t.clone(), value: *v, pos: self.pos() };
            self.i += 1;
            return Ok(n);
        }
        self.expected("a number")
    }
    fn names(&mut self, what: &str) -> R<Vec<Name>> {
        let mut v = vec![self.name(what)?];
        while self.accept(",") {
            v.push(self.name(what)?);
        }
        Ok(v)
    }

    fn term(&mut self) -> R<Term> {
        let stoich = match self.peek() {
            Some(Tok::Num(..)) => Some(self.number()?),
            _ => None,
        };
        if let Some(n) = &stoich {
            if n.value <= 0.0 {
                return Err(Diag::new(n.pos, "a stoichiometry must be greater than zero"));
            }
        }
        let fixed = self.accept("$");
        Ok(Term { stoich, fixed, name: self.name("a species name")? })
    }

    /// Possibly empty list of terms joined by '+'.
    fn side(&mut self) -> R<Vec<Term>> {
        if !matches!(self.peek(), Some(Tok::Id(_) | Tok::Num(..))) && !self.is("$") {
            return Ok(vec![]);
        }
        let mut v = vec![self.term()?];
        while self.accept("+") {
            v.push(self.term()?);
        }
        Ok(v)
    }

    /// True for a reversible arrow.
    fn arrow(&mut self) -> R<bool> {
        if self.accept("->") {
            Ok(true)
        } else if self.accept("=>") {
            Ok(false)
        } else {
            self.expected("'->' (reversible) or '=>' (irreversible)")
        }
    }

    fn reaction(&mut self) -> R<Stmt> {
        let name = self.name("a reaction name")?;
        self.expect(":")?;
        let reactants = self.side()?;
        let reversible = self.arrow()?;
        let products = self.side()?;
        let (mut cof_in, mut cof_out) = (vec![], vec![]);
        if self.accept("[") {
            cof_in = self.side()?;
            let pos = self.pos();
            if self.arrow()? != reversible {
                return Err(Diag::new(pos, "the arrow inside [...] must match the reaction's arrow"));
            }
            cof_out = self.side()?;
            self.expect("]")?;
        }
        if reactants.is_empty() && products.is_empty() {
            return Err(Diag::new(name.pos, format!("reaction '{}' needs a species outside [...]", name.text)));
        }
        let mut rate = None;
        if let Some(Tok::Rest(r)) = self.peek() {
            rate = Some(r.clone()).filter(|r| !r.is_empty());
            self.i += 1;
        }
        Ok(Stmt::Reaction(ReactionStmt { name, reversible, reactants, products, cof_in, cof_out, rate }))
    }

    fn place(&mut self) -> R<Stmt> {
        let name = self.name("a species name")?;
        if self.accept_word("at") {
            self.expect("(")?;
            let x = self.number()?.value;
            self.expect(",")?;
            let y = self.number()?.value;
            self.expect(")")?;
            return Ok(Stmt::Place { name, how: Placement::At(x, y) });
        }
        let rel = if self.accept_word("left") {
            Relation::LeftOf
        } else if self.accept_word("right") {
            Relation::RightOf
        } else if self.accept_word("above") {
            Relation::Above
        } else if self.accept_word("below") {
            Relation::Below
        } else {
            return self.expected("'left of', 'right of', 'above', 'below' or 'at'");
        };
        if matches!(rel, Relation::LeftOf | Relation::RightOf) && !self.accept_word("of") {
            return self.expected("'of'");
        }
        let target = self.name("a species or reaction name")?;
        let mut by = None;
        if self.accept_word("by") {
            let n = self.number()?;
            if n.value <= 0.0 {
                return Err(Diag::new(n.pos, "the distance after 'by' must be greater than zero"));
            }
            by = Some(n.value);
        }
        Ok(Stmt::Place { name, how: Placement::Relative { rel, target, by } })
    }

    fn style(&mut self) -> R<Stmt> {
        let target = self.name("a name, or 'species', 'reactions' or 'cofactors'")?;
        self.expect("{")?;
        let mut props = Vec::new();
        while !self.is("}") {
            let key = self.name("a property name")?;
            self.expect(":")?;
            let pos = self.pos();
            let value = match self.peek() {
                Some(Tok::Id(s)) => Value::Word(s.clone()),
                Some(Tok::Num(_, v)) => Value::Num(*v),
                Some(Tok::Color(s)) => Value::Color(s.clone()),
                Some(Tok::Str(s)) => Value::Str(s.clone()),
                _ => return self.expected("a value"),
            };
            self.i += 1;
            props.push(Property { key, value, pos });
            if !self.accept(";") && !self.is("}") {
                return self.expected("';' or '}'");
            }
        }
        self.expect("}")?;
        Ok(Stmt::Style { target, props })
    }

    fn statement(&mut self) -> R<Stmt> {
        // The second token decides first, so that a name such as 'place' or
        // 'cycle' can still be used for a species or reaction.
        // `name: A -o R` is a named regulation, as in Antimony.
        if let (Some(Tok::Sym(":")), Some(activates)) = (self.peek2(), self.op_at(3)) {
            let name = Some(self.name("a name")?);
            self.i += 1;
            let species = self.name("a species name")?;
            self.i += 1;
            return Ok(Stmt::Regulation { name, species, activates, reaction: self.name("a reaction name")? });
        }
        match self.peek2() {
            Some(Tok::Sym(":")) => return self.reaction(),
            Some(Tok::Sym(op @ ("-|" | "-o"))) => {
                let activates = *op == "-o";
                let species = self.name("a species name")?;
                self.i += 1;
                return Ok(Stmt::Regulation { name: None, species, activates, reaction: self.name("a reaction name")? });
            }
            Some(Tok::Sym("=")) => {
                let name = self.name("a name")?;
                self.i += 1;
                if let Some(Tok::Rest(value)) = self.peek() {
                    let value = value.clone();
                    self.i += 1;
                    return Ok(Stmt::Assign { name, value });
                }
                return self.expected("a value");
            }
            Some(Tok::Id(s)) if s == "is" => {
                let name = self.name("a name")?;
                self.i += 1;
                if let Some(Tok::Str(s)) = self.peek() {
                    let text = s.clone();
                    self.i += 1;
                    return Ok(Stmt::Label { name, text });
                }
                return self.expected("a label in double quotes");
            }
            _ => {}
        }
        let kw = self.name("a statement")?;
        match kw.text.as_str() {
            "compartment" => {
                let name = self.name("a compartment name")?;
                let mut members = vec![];
                if self.accept("{") {
                    members = self.names("a species name")?;
                    self.expect("}")?;
                }
                Ok(Stmt::Compartment { name, members })
            }
            "direction" => {
                for (w, dir) in [
                    ("down", Direction::Down),
                    ("up", Direction::Up),
                    ("left", Direction::Left),
                    ("right", Direction::Right),
                ] {
                    if self.accept_word(w) {
                        return Ok(Stmt::Direction { pos: kw.pos, dir });
                    }
                }
                self.expected("'down', 'up', 'left' or 'right'")
            }
            "place" => self.place(),
            "align" => {
                let row = self.accept_word("row");
                if !row && !self.accept_word("column") {
                    return self.expected("'row' or 'column'");
                }
                self.expect(":")?;
                let pos = self.pos();
                let members = self.names("a species name")?;
                if members.len() < 2 {
                    return Err(Diag::new(pos, "'align' needs at least two species"));
                }
                Ok(Stmt::Align { row, members })
            }
            "cycle" => {
                let name = self.name("a cycle name")?;
                let ccw = self.accept_word("counterclockwise");
                if !ccw {
                    self.accept_word("clockwise");
                }
                self.expect(":")?;
                let members = self.names("a species name")?;
                if members.len() < 3 {
                    return Err(Diag::new(name.pos, "'cycle' needs at least three species"));
                }
                Ok(Stmt::Cycle { name, clockwise: !ccw, members })
            }
            "style" => self.style(),
            "collapse" => {
                if self.accept_word("complexes") {
                    Ok(Stmt::CollapseComplexes { pos: kw.pos })
                } else {
                    self.expected("'complexes'")
                }
            }
            "pathway" => Err(Diag::new(kw.pos, "only one pathway is allowed per file")),
            _ => Err(Diag::new(
                kw.pos,
                format!("'{}' does not start a statement (a reaction is written 'Name: A => B')", kw.text),
            )),
        }
    }

    fn finish(&mut self) -> R<()> {
        // A trailing ';' is an easy habit to carry over from Antimony.
        if matches!(self.peek(), Some(Tok::Rest(r)) if r.is_empty()) {
            self.i += 1;
        }
        if self.peek().is_some() { self.expected("end of line") } else { Ok(()) }
    }
}

pub fn parse(src: &str) -> Result<Script, Vec<Diag>> {
    let mut errs = Vec::new();
    let mut name: Option<Name> = None;
    let mut stmts = Vec::new();
    let mut ended = false;
    let mut last = Pos { line: 1, col: 1 };
    // An open `function` block: its first line and the text so far.
    let mut function: Option<(Pos, String)> = None;
    for (k, text) in src.trim_start_matches('\u{feff}').lines().enumerate() {
        if let Some((_, body)) = &mut function {
            body.push('\n');
            body.push_str(text.trim_end());
            if text.trim() == "end" {
                let (_, body) = function.take().unwrap();
                stmts.push(Stmt::Function { text: body });
            }
            continue;
        }
        if name.is_some() && !ended && text.trim_start().starts_with("function ") {
            let pos = Pos { line: k + 1, col: text.len() - text.trim_start().len() + 1 };
            function = Some((pos, text.trim().to_string()));
            continue;
        }
        let toks = match lex_line(text, k + 1) {
            Ok(t) => t,
            Err(e) => {
                errs.push(e);
                continue;
            }
        };
        if toks.is_empty() {
            continue;
        }
        last = Pos { line: k + 1, col: text.trim_end().chars().count() + 1 };
        let mut ln = Line { toks, i: 0, end: last };
        if ended {
            errs.push(Diag::new(ln.pos(), "nothing may follow 'end'"));
            break;
        }
        if name.is_none() {
            let header = if ln.accept_word("pathway") {
                ln.name("a pathway name").and_then(|n| ln.finish().map(|_| n))
            } else {
                Err(Diag::new(ln.pos(), "a script starts with 'pathway Name'"))
            };
            match header {
                Ok(n) => name = Some(n),
                Err(e) => {
                    errs.push(e);
                    return Err(errs);
                }
            }
            continue;
        }
        if ln.peek2().is_none_or(|t| matches!(t, Tok::Rest(_))) && ln.accept_word("end") {
            ended = true;
            if let Err(e) = ln.finish() {
                errs.push(e);
            }
            continue;
        }
        match ln.statement().and_then(|s| ln.finish().map(|_| s)) {
            Ok(s) => stmts.push(s),
            Err(e) => errs.push(e),
        }
    }
    if let Some((pos, _)) = function {
        errs.push(Diag::new(pos, "missing 'end' for this function"));
    }
    if !ended && errs.is_empty() {
        let what = if name.is_none() { "the script is empty" } else { "missing 'end'" };
        errs.push(Diag::new(last, what));
    }
    match name {
        Some(name) if errs.is_empty() => Ok(Script { name, stmts }),
        _ => Err(errs),
    }
}
