//! Statements as written, before any name checking.

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Pos {
    pub line: usize,
    pub col: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Name {
    pub text: String,
    pub pos: Pos,
}

/// A number keeps its source text so that export does not reformat it.
#[derive(Debug, Clone, PartialEq)]
pub struct Num {
    pub text: String,
    pub value: f64,
    pub pos: Pos,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Term {
    pub stoich: Option<Num>,
    pub fixed: bool,
    pub name: Name,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ReactionStmt {
    pub name: Name,
    pub reversible: bool,
    pub reactants: Vec<Term>,
    pub products: Vec<Term>,
    pub cof_in: Vec<Term>,
    pub cof_out: Vec<Term>,
    pub rate: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Direction {
    #[default]
    Down,
    Up,
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Relation {
    LeftOf,
    RightOf,
    Above,
    Below,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Placement {
    Relative { rel: Relation, target: Name, by: Option<f64> },
    At(f64, f64),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Word(String),
    Num(f64),
    Color(String),
    Str(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Property {
    pub key: Name,
    pub value: Value,
    pub pos: Pos,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Stmt {
    Reaction(ReactionStmt),
    Regulation { name: Option<Name>, species: Name, activates: bool, reaction: Name },
    Label { name: Name, text: String },
    Compartment { name: Name, members: Vec<Name> },
    Assign { name: Name, value: String },
    Direction { pos: Pos, dir: Direction },
    Place { name: Name, how: Placement },
    Align { row: bool, members: Vec<Name> },
    Cycle { name: Name, clockwise: bool, members: Vec<Name> },
    Style { target: Name, props: Vec<Property> },
    /// An Antimony function definition, kept as written for export.
    Function { text: String },
    /// `collapse complexes`: draw enzyme mechanisms as catalysed reactions.
    CollapseComplexes { pos: Pos },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Script {
    pub name: Name,
    pub stmts: Vec<Stmt>,
}
