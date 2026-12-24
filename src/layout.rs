//! Places everything and produces a `Scene`.
//!
//! 1. Main species are ranked along the flow direction, then spread across it.
//!    A cycle is one large block in that ranking.
//! 2. `place` overrides are applied.
//! 3. Each reaction gets a junction point J that all its curves pass through.
//! 4. Cofactors, regulators and labels take the least crowded of a few
//!    candidate positions around J.

use crate::ast::{Direction, Pos, Relation};
use crate::geom::{p, Cubic, Rect, P};
use crate::model::{self, How, Item, Model, Part, Style};
use crate::scene::{text_width, Scene, Shape};
use crate::Diag;
use std::collections::HashMap;
use std::f64::consts::PI;

const RANK_GAP: f64 = 90.0; // between box edges, along the flow
const CROSS_GAP: f64 = 45.0; // between box edges, across the flow
const BOW: f64 = 34.0; // how far each arc of a pair of opposite reactions bulges
const CHAIN_GAP: f64 = 100.0; // between box edges in a row of modification forms
const SIDE_GAP: f64 = 75.0; // extra room for cofactors and regulators
const PLACE_GAP: f64 = 45.0; // default edge distance for `place`
const ARROW_GAP: f64 = 4.0; // between an arrow tip and its box
const INK: &str = "#333333";
const NO_NODE: usize = usize::MAX;

pub struct Output {
    pub scene: Scene,
    pub warnings: Vec<String>,
}

/// A drawn species. One species may have several nodes.
struct Node {
    sp: usize,
    text: String,
    rect: Rect,
    style: Style,
    placed: bool,
    /// The reaction a cofactor or regulator copy belongs to.
    rxn: Option<usize>,
}

struct Edge {
    /// Connected segments, at least one.
    path: Vec<Cubic>,
    /// The regulation this line draws, if it is one.
    regulation: Option<usize>,
    rxn: usize,
    tail: Tip,
    head: Tip,
}

#[derive(Clone, Copy, PartialEq)]
enum Tip {
    None,
    Arrow,
    Bar,
    Circle,
}

struct Junction {
    j: P,
    /// Unit direction of the reaction at J.
    d: P,
    /// For a reaction on a cycle, the side facing away from its center.
    outward: Option<f64>,
}

/// Everything already on the page, used to score candidate positions.
/// Points and line pieces are also filed by grid cell, so that a check only
/// looks at what is nearby; the answers are the same as checking everything.
#[derive(Default)]
struct World {
    rects: Vec<(usize, Rect)>,
    points: Vec<P>,
    lines: Vec<(P, P)>,
    point_cells: HashMap<(i32, i32), Vec<usize>>,
    line_cells: HashMap<(i32, i32), Vec<usize>>,
    /// Indexed by node: is it a species in the pathway? Lines must not run through those.
    solid: Vec<bool>,
}

const CELL: f64 = 24.0;

fn cell(q: P) -> (i32, i32) {
    ((q.x / CELL).floor() as i32, (q.y / CELL).floor() as i32)
}

/// The grid cells that a box from `lo` to `hi` touches.
fn cells(lo: P, hi: P) -> impl Iterator<Item = (i32, i32)> {
    let (a, b) = (cell(lo), cell(hi));
    (a.0..=b.0).flat_map(move |x| (a.1..=b.1).map(move |y| (x, y)))
}

fn crosses(a: (P, P), b: (P, P)) -> bool {
    let turn = |p: P, q: P, r: P| (q - p).normal().dot(r - p);
    turn(a.0, a.1, b.0) * turn(a.0, a.1, b.1) < 0.0 && turn(b.0, b.1, a.0) * turn(b.0, b.1, a.1) < 0.0
}

fn span(a: P, b: P, pad: f64) -> (P, P) {
    (p(a.x.min(b.x) - pad, a.y.min(b.y) - pad), p(a.x.max(b.x) + pad, a.y.max(b.y) + pad))
}

impl World {
    /// Indices of the points within the box from `lo` to `hi` (and perhaps a few more).
    fn points_near(&self, lo: P, hi: P) -> Vec<usize> {
        let mut v: Vec<usize> = cells(lo, hi).filter_map(|c| self.point_cells.get(&c)).flatten().copied().collect();
        v.sort_unstable();
        v.dedup();
        v
    }
    fn lines_near(&self, lo: P, hi: P) -> Vec<usize> {
        let mut v: Vec<usize> = cells(lo, hi).filter_map(|c| self.line_cells.get(&c)).flatten().copied().collect();
        v.sort_unstable();
        v.dedup();
        v
    }
    fn rect_cost(&self, r: Rect) -> f64 {
        let g = r.grow(3.0);
        let a: f64 = self.rects.iter().map(|(_, o)| g.overlap(o)).sum();
        let lo = p(g.c.x - g.hw, g.c.y - g.hh);
        let hi = p(g.c.x + g.hw, g.c.y + g.hh);
        let inside = self.points_near(lo, hi).into_iter().filter(|i| g.contains(self.points[*i])).count();
        a * 3.0 + inside as f64 * 2.0
    }
    fn curve_cost(&self, c: &Cubic, skip: &[usize]) -> f64 {
        let mut cost = 0.0;
        // Boxes are checked at close intervals: a long curve can clip a corner
        // between two of its drawing samples.
        for (_, r) in self.rects.iter().filter(|(id, _)| !skip.contains(id)) {
            let r = r.grow(5.0);
            let hits = (0..=200).filter(|i| r.contains(c.at(*i as f64 / 200.0))).count();
            cost += hits as f64 * 0.5 + if hits > 0 { 4.0 } else { 0.0 };
        }
        let pts: Vec<P> = c.samples().collect();
        for q in &pts {
            let near = self.points_near(*q - p(4.0, 4.0), *q + p(4.0, 4.0));
            if near.into_iter().any(|i| (self.points[i] - *q).len() < 4.0) {
                cost += 0.5;
            }
        }
        let hits = |w: &[P]| {
            let (lo, hi) = span(w[0], w[1], 0.0);
            self.lines_near(lo, hi).into_iter().filter(|i| crosses((w[0], w[1]), self.lines[*i])).count()
        };
        cost + pts.windows(2).map(hits).sum::<usize>() as f64 * 8.0
    }
    /// Cost of a straight segment. It should also keep a visible distance from
    /// boxes and not run along another line.
    fn line_cost(&self, a: P, b: P, skip: &[usize]) -> f64 {
        let line = Cubic::line(a, b);
        let u = (b - a).unit_or(p(1.0, 0.0));
        let length = (b - a).len();
        let close = |q: P| {
            let v = q - a;
            (0.0..=length).contains(&v.dot(u)) && v.dot(u.normal()).abs() < 7.0
        };
        let samples: Vec<P> = (0..=200).map(|i| line.at(i as f64 / 200.0)).collect();
        let (mut near, mut through) = (0, 0);
        for (id, r) in self.rects.iter().filter(|(id, _)| !skip.contains(id)) {
            if samples.iter().any(|q| r.grow(12.0).contains(*q)) {
                near += 1;
                // Running through a species box is the worst thing a line can do.
                if self.solid.get(*id).copied().unwrap_or(false) && samples.iter().any(|q| r.contains(*q)) {
                    through += 1;
                }
            }
        }
        let (lo, hi) = span(a, b, 7.0);
        let along = self.points_near(lo, hi).into_iter().filter(|i| close(self.points[*i])).count();
        self.curve_cost(&line, skip) + near as f64 * 4.0 + along as f64 + through as f64 * 40.0
    }
    fn add_curve(&mut self, c: &Cubic) {
        let pts: Vec<P> = c.samples().collect();
        for w in pts.windows(2) {
            let (lo, hi) = span(w[0], w[1], 0.0);
            for k in cells(lo, hi) {
                self.line_cells.entry(k).or_default().push(self.lines.len());
            }
            self.lines.push((w[0], w[1]));
        }
        for q in pts {
            self.point_cells.entry(cell(q)).or_default().push(self.points.len());
            self.points.push(q);
        }
    }
}

/// The candidate with the lowest cost; the first one wins a tie.
fn best<T>(items: impl IntoIterator<Item = (T, f64)>) -> T {
    let mut it = items.into_iter();
    let mut top = it.next().expect("at least one candidate");
    for c in it {
        if c.1 < top.1 - 1e-9 {
            top = c;
        }
    }
    top.0
}

/// Like `best`, for candidates whose cost is a known preference plus a measured
/// cost that is never negative. Candidates are measured in order of preference,
/// and the search stops once no remaining one could win, which skips most of the
/// measuring when a good candidate comes early.
fn best_bounded<T>(items: Vec<(T, f64)>, measure: impl Fn(&T) -> f64) -> T {
    let measure = &measure;
    let mut order: Vec<usize> = (0..items.len()).collect();
    order.sort_by(|a, b| items[*a].1.total_cmp(&items[*b].1).then(a.cmp(b)));
    let mut top: Option<(usize, f64)> = None;
    for i in order {
        let base = items[i].1;
        if let Some((_, total)) = top {
            if base > total + 1e-9 {
                break;
            }
        }
        let total = base + measure(&items[i].0);
        let wins = match top {
            None => true,
            Some((j, t)) => total < t - 1e-9 || ((total - t).abs() <= 1e-9 && i < j),
        };
        if wins {
            top = Some((i, total));
        }
    }
    let (i, _) = top.expect("at least one candidate");
    items.into_iter().nth(i).unwrap().0
}

/// A stoichiometry worth showing.
fn shown_stoich(part: &Part) -> Option<&String> {
    part.stoich.as_ref().filter(|s| s.parse::<f64>() != Ok(1.0))
}

fn make_node(m: &Model, sp: usize, text: String, cofactor: bool, rxn: Option<usize>) -> Node {
    let base = if cofactor {
        let plain = Style { shape: Some(model::Shape::None), font: Some(11.0), ..Style::default() };
        m.styles.cofactors.clone().over(&plain)
    } else {
        m.styles.species.clone()
    };
    let style = m.styles.by_species.get(&sp).cloned().unwrap_or_default().over(&base).over(&Style {
        fill: Some("white".into()),
        stroke: Some(INK.into()),
        width: Some(1.2),
        shape: Some(model::Shape::Rounded),
        font: Some(13.0),
        ..Style::default()
    });
    let font = style.font.unwrap();
    let (px, py) = match style.shape.unwrap() {
        model::Shape::None => (2.0, 1.0),
        model::Shape::Ellipse => (16.0, 9.0),
        _ => (10.0, 6.0),
    };
    let rect = Rect { c: P::default(), hw: text_width(&text, font) / 2.0 + px, hh: font * 0.6 + py };
    Node { sp, text, rect, style, placed: false, rxn }
}

/// Positions `x` closest to `want` (weighted least squares) that keep
/// `x[i+1] - x[i] >= sep[i]`: isotonic regression by pooling neighbors.
fn spread(want: &[f64], weight: &[f64], sep: &[f64]) -> Vec<f64> {
    let mut shift = vec![0.0; want.len()];
    for i in 1..want.len() {
        shift[i] = shift[i - 1] + sep[i - 1];
    }
    let mut pools: Vec<(f64, f64, usize)> = Vec::new(); // mean, weight, count
    for i in 0..want.len() {
        pools.push((want[i] - shift[i], weight[i], 1));
        while pools.len() > 1 && pools[pools.len() - 2].0 > pools[pools.len() - 1].0 {
            let b = pools.pop().unwrap();
            let a = pools.pop().unwrap();
            let w = a.1 + b.1;
            pools.push(((a.0 * a.1 + b.0 * b.1) / w, w, a.2 + b.2));
        }
    }
    let flat = pools.iter().flat_map(|q| std::iter::repeat_n(q.0, q.2));
    flat.zip(&shift).map(|(v, s)| v + s).collect()
}

/// Rank of each group: longest path from a source, ignoring edges that close a loop.
fn rank_groups(n: usize, edges: &[(usize, usize)]) -> Vec<usize> {
    let mut succ: Vec<Vec<usize>> = vec![vec![]; n];
    let mut has_pred = vec![false; n];
    for &(a, b) in edges {
        if a != b && !succ[a].contains(&b) {
            succ[a].push(b);
            has_pred[b] = true;
        }
    }
    // Depth-first search, sources first; 1 = on the stack, 2 = done.
    let mut state = vec![0u8; n];
    let mut order = Vec::new();
    let mut back = Vec::new();
    let roots: Vec<usize> = (0..n).filter(|i| !has_pred[*i]).chain(0..n).collect();
    for root in roots {
        if state[root] != 0 {
            continue;
        }
        state[root] = 1;
        let mut stack = vec![(root, 0)];
        while let Some((v, k)) = stack.pop() {
            let Some(&w) = succ[v].get(k) else {
                state[v] = 2;
                order.push(v);
                continue;
            };
            stack.push((v, k + 1));
            match state[w] {
                0 => {
                    state[w] = 1;
                    stack.push((w, 0));
                }
                1 => back.push((v, w)),
                _ => {}
            }
        }
    }
    for (a, b) in back {
        succ[a].retain(|w| *w != b);
    }
    let mut rank = vec![0; n];
    for &v in order.iter().rev() {
        for &w in &succ[v] {
            rank[w] = rank[w].max(rank[v] + 1);
        }
    }
    // Pull sources down next to what they feed.
    for v in 0..n {
        if !has_pred[v] {
            if let Some(r) = succ[v].iter().map(|w| rank[*w]).min() {
                rank[v] = r - 1;
            }
        }
    }
    rank
}

struct Flow {
    /// Unit vector along the flow, and across it.
    along: P,
    across: P,
}

impl Flow {
    fn new(d: Direction) -> Flow {
        let (along, across) = match d {
            Direction::Down => (p(0.0, 1.0), p(1.0, 0.0)),
            Direction::Up => (p(0.0, -1.0), p(1.0, 0.0)),
            Direction::Right => (p(1.0, 0.0), p(0.0, 1.0)),
            Direction::Left => (p(-1.0, 0.0), p(0.0, 1.0)),
        };
        Flow { along, across }
    }
    fn vertical(&self) -> bool {
        self.along.x == 0.0
    }
    /// Half sizes (along, across) of a box.
    fn half(&self, r: &Rect) -> (f64, f64) {
        if self.vertical() { (r.hh, r.hw) } else { (r.hw, r.hh) }
    }
}

/// A single species or a whole cycle.
struct Block {
    /// (species, offset from the block center)
    members: Vec<(usize, P)>,
    half_along: f64,
    half_across: f64,
}

/// How many cofactors beyond the first stand in a line, at most, beside the chosen reactions.
fn extra_cofactors(m: &Model, pick: impl Fn(&model::Reaction) -> bool) -> f64 {
    let most = m.reactions.iter().filter(|r| pick(r)).map(|r| r.cof_in.len().max(r.cof_out.len())).max();
    most.unwrap_or(0).saturating_sub(1) as f64
}

/// The one species on each side of a reaction, if it has exactly one each.
fn uni_uni(r: &model::Reaction) -> Option<(usize, usize)> {
    let (a, b) = (distinct(&r.reactants), distinct(&r.products));
    (a.len() == 1 && b.len() == 1 && a[0] != b[0]).then(|| (a[0], b[0]))
}

/// Is reaction `ri` one of a pair that undo each other, such as a phosphorylation
/// and its dephosphorylation? Such pairs are drawn as two arcs. The other half
/// may have more species, as a phosphotransfer `XP + Y => X + YP` undoes `X => XP`.
fn paired(m: &Model, ri: usize) -> bool {
    let Some((a, b)) = uni_uni(&m.reactions[ri]) else { return false };
    let has = |list: &[Part], s: usize| list.iter().any(|q| q.sp == s);
    m.reactions.iter().enumerate().any(|(i, r)| i != ri && has(&r.reactants, b) && has(&r.products, a))
}

/// The steps of modification cycles that reaction `ri` takes part in: species
/// pairs (from, to). A paired one-to-one reaction is one step; a reaction with
/// more species contributes each move that a one-to-one reaction undoes.
fn cycle_steps(m: &Model, ri: usize) -> Vec<(usize, usize)> {
    let r = &m.reactions[ri];
    if let Some((a, b)) = uni_uni(r) {
        return if paired(m, ri) { vec![(a, b)] } else { vec![] };
    }
    let mut steps = Vec::new();
    for a in distinct(&r.reactants) {
        for b in distinct(&r.products) {
            if a != b && m.reactions.iter().any(|o| uni_uni(o) == Some((b, a))) {
                steps.push((a, b));
            }
        }
    }
    steps
}

/// Species linked to each other only by pairs of opposite reactions, such as
/// X, Xp and Xpp: each chain is drawn as a row, in order. Species positioned by
/// `cycle`, `align` or `place` are left alone.
fn modification_chains(m: &Model) -> Vec<Vec<usize>> {
    let ns = m.species.len();
    let fixed = |s: usize| {
        m.cycles.iter().any(|c| c.members.contains(&s))
            || m.aligns.iter().any(|a| a.members.contains(&s))
            || m.places.iter().any(|p| p.sp == s)
    };
    // Every main reaction of an eligible species is a step of a cycle for it.
    let steps: Vec<Vec<(usize, usize)>> = (0..m.reactions.len()).map(|i| cycle_steps(m, i)).collect();
    let eligible: Vec<bool> = (0..ns)
        .map(|s| {
            let in_step = |i: usize| steps[i].iter().any(|&(a, b)| a == s || b == s);
            let touches = |r: &model::Reaction| r.reactants.iter().chain(&r.products).any(|q| q.sp == s);
            m.species[s].main
                && !fixed(s)
                && m.reactions.iter().enumerate().all(|(i, r)| !touches(r) || in_step(i))
        })
        .collect();
    let mut next: Vec<Vec<usize>> = vec![vec![]; ns];
    for &(a, b) in steps.iter().flatten() {
        if eligible[a] && eligible[b] && !next[a].contains(&b) {
            next[a].push(b);
            next[b].push(a);
        }
    }
    // The first reaction in the script that starts at a species sets which end comes first.
    let first_use = |s: usize| steps.iter().position(|st| st.iter().any(|&(a, _)| a == s));
    let mut seen = vec![false; ns];
    let mut chains = Vec::new();
    for s in 0..ns {
        if seen[s] || next[s].is_empty() {
            continue;
        }
        let mut part = vec![s];
        seen[s] = true;
        let mut k = 0;
        while k < part.len() {
            for &t in &next[part[k]] {
                if !seen[t] {
                    seen[t] = true;
                    part.push(t);
                }
            }
            k += 1;
        }
        // Only a simple line of species makes a row.
        let ends: Vec<usize> = part.iter().copied().filter(|x| next[*x].len() == 1).collect();
        if ends.len() != 2 || part.iter().any(|x| next[*x].len() > 2) {
            continue;
        }
        let start = *ends.iter().min_by_key(|e| first_use(**e).unwrap_or(usize::MAX)).unwrap();
        let mut order = vec![start];
        while order.len() < part.len() {
            let last = *order.last().unwrap();
            let before = order.get(order.len().wrapping_sub(2)).copied();
            order.push(*next[last].iter().find(|t| Some(**t) != before).unwrap());
        }
        chains.push(order);
    }
    chains
}

/// For each regulation: is it an activation from one part of the network to a
/// separate part, as an active kinase activating the next level of a cascade?
/// Such signals order the levels, and are drawn as direct lines.
fn signals(m: &Model) -> Vec<bool> {
    let mut part: Vec<usize> = (0..m.species.len()).collect();
    fn root(part: &mut [usize], mut x: usize) -> usize {
        while part[x] != x {
            part[x] = part[part[x]];
            x = part[x];
        }
        x
    }
    for r in &m.reactions {
        for a in &r.reactants {
            for b in &r.products {
                let (ra, rb) = (root(&mut part, a.sp), root(&mut part, b.sp));
                part[ra] = rb;
            }
        }
    }
    m.regulations
        .iter()
        .map(|g| {
            let r = &m.reactions[g.rxn];
            let joined = r.reactants.iter().chain(&r.products).any(|q| root(&mut part, q.sp) == root(&mut part, g.sp));
            g.activates && m.species[g.sp].main && !joined && !r.reactants.is_empty()
        })
        .collect()
}

/// Should the regulator of reaction `ri` sit upstream of the reaction's row? An
/// arc of a modification cycle bulges to one side, and its enzyme belongs on
/// that side so that its line can come straight in. Other reactions: upstream.
fn regulator_upstream(m: &Model, chains: &[Vec<usize>], ri: usize, flow: &Flow) -> bool {
    let Some((a, b)) = uni_uni(&m.reactions[ri]) else { return true };
    let Some(chain) = chains.iter().find(|c| c.contains(&a) && c.contains(&b)) else { return true };
    let pos = |s: usize| chain.iter().position(|x| *x == s).unwrap();
    // A reaction that runs along the row bulges to the normal side of its direction.
    let side = flow.across.normal() * if pos(b) > pos(a) { 1.0 } else { -1.0 };
    side.dot(flow.along) < 0.0
}

/// Each row of modification forms may run either way. Choose the directions so
/// that as few pairs of rows as possible need to be both above and below each
/// other (one enzyme from each row acting on an arc of the other).
fn orient_chains(m: &Model, mut chains: Vec<Vec<usize>>, signals: &[(usize, usize)], flow: &Flow) -> Vec<Vec<usize>> {
    let unit = |chains: &[Vec<usize>], s: usize| chains.iter().position(|c| c.contains(&s)).unwrap_or(chains.len() + s);
    let involved: Vec<usize> = (0..chains.len())
        .filter(|c| signals.iter().any(|&(sp, ri)| chains[*c].contains(&sp) || chains[*c].contains(&m.reactions[ri].reactants[0].sp)))
        .collect();
    if involved.is_empty() || involved.len() > 10 {
        return chains;
    }
    let conflicts = |chains: &[Vec<usize>]| {
        let mut pairs: Vec<(usize, usize)> = Vec::new();
        for &(sp, ri) in signals {
            let (a, b) = (unit(chains, sp), unit(chains, m.reactions[ri].reactants[0].sp));
            pairs.push(if regulator_upstream(m, chains, ri, flow) { (a, b) } else { (b, a) });
        }
        pairs.iter().filter(|(a, b)| pairs.contains(&(*b, *a))).count()
    };
    let mut best = (conflicts(&chains), 0u32, 0usize);
    for mask in 1..(1usize << involved.len()) {
        let mut trial = chains.clone();
        for (k, c) in involved.iter().enumerate() {
            if mask >> k & 1 == 1 {
                trial[*c].reverse();
            }
        }
        let score = (conflicts(&trial), mask.count_ones(), mask);
        if score < best {
            best = score;
        }
    }
    for (k, c) in involved.iter().enumerate() {
        if best.2 >> k & 1 == 1 {
            chains[*c].reverse();
        }
    }
    chains
}

/// Step 1: positions of the main species.
fn place_main(m: &Model, nodes: &mut [Node], flow: &Flow) -> Result<(), Vec<Diag>> {
    let ns = m.species.len();
    // Does a species touch a reaction that has cofactors or regulators beside it?
    let has_side = |sp: usize| {
        m.reactions.iter().enumerate().any(|(i, r)| {
            r.reactants.iter().chain(&r.products).any(|q| q.sp == sp)
                && (!r.cof_in.is_empty() || !r.cof_out.is_empty() || m.regulations.iter().any(|g| g.rxn == i))
        })
    };

    let mut blocks: Vec<Block> = Vec::new();
    let mut block_of = vec![NO_NODE; ns];
    for c in &m.cycles {
        let k = c.members.len() as f64;
        let largest = |f: fn(&Rect) -> f64| c.members.iter().map(|s| f(&nodes[*s].rect)).fold(0.0, f64::max);
        let (hw, hh) = (largest(|r| r.hw), largest(|r| r.hh));
        let crowd = extra_cofactors(m, |r| r.reactants.iter().chain(&r.products).any(|q| c.members.contains(&q.sp)));
        let radius = (1.2 * hw + 80.0 + 36.0 * crowd) / (2.0 * (PI / k).sin());
        let turn = if c.clockwise { 1.0 } else { -1.0 };
        let mut members = Vec::new();
        for (i, &s) in c.members.iter().enumerate() {
            let a = -PI / 2.0 + turn * 2.0 * PI * i as f64 / k;
            members.push((s, p(a.cos(), a.sin()) * radius));
            block_of[s] = blocks.len();
        }
        let room = if c.members.iter().any(|s| has_side(*s)) { 45.0 } else { 0.0 };
        let (half_along, half_across) = flow.half(&Rect { c: P::default(), hw, hh }.grow(radius + room));
        blocks.push(Block { members, half_along, half_across });
    }
    let signal_list: Vec<(usize, usize)> =
        m.regulations.iter().zip(signals(m)).filter(|(_, is)| *is).map(|(g, _)| (g.sp, g.rxn)).collect();
    let chains = orient_chains(m, modification_chains(m), &signal_list, flow);
    for chain in chains.clone() {
        // Room for the arcs, and for enzymes that come in from above and below.
        let enzymes = m.regulations.iter().any(|g| {
            uni_uni(&m.reactions[g.rxn]).is_some_and(|(a, _)| chain.contains(&a)) && !m.species[g.sp].main
        });
        let half = |s: usize| flow.half(&nodes[s].rect);
        let total: f64 = chain.iter().map(|s| 2.0 * half(*s).1).sum::<f64>() + CHAIN_GAP * (chain.len() - 1) as f64;
        let mut x = -total / 2.0;
        let mut members = Vec::new();
        for &s in &chain {
            x += half(s).1;
            members.push((s, flow.across * x));
            x += half(s).1 + CHAIN_GAP;
            block_of[s] = blocks.len();
        }
        let deepest = chain.iter().map(|s| half(*s).0).fold(0.0, f64::max);
        let half_along = deepest + BOW + if enzymes { 55.0 } else { 12.0 };
        blocks.push(Block { members, half_along, half_across: total / 2.0 });
    }
    for s in 0..ns {
        if m.species[s].main && block_of[s] == NO_NODE {
            let (half_along, half_across) = flow.half(&nodes[s].rect);
            block_of[s] = blocks.len();
            blocks.push(Block { members: vec![(s, P::default())], half_along, half_across });
        }
    }
    let nb = blocks.len();

    // One kind of alignment merges ranks; the other shares a position across the flow.
    let mut group: Vec<usize> = (0..nb).collect();
    let mut same_rank: Vec<Vec<usize>> = Vec::new();
    let mut same_cross: Vec<(Vec<usize>, Pos)> = Vec::new();
    for a in &m.aligns {
        let ids: Vec<usize> = a.members.iter().map(|s| block_of[*s]).collect();
        if a.row == flow.vertical() {
            for w in ids.windows(2) {
                let (from, to) = (group[w[1]], group[w[0]]);
                group.iter_mut().filter(|g| **g == from).for_each(|g| *g = to);
            }
            same_rank.push(ids);
        } else {
            same_cross.push((ids, a.pos));
        }
    }
    let mut edges = Vec::new(); // species pairs
    for r in &m.reactions {
        for a in &r.reactants {
            edges.extend(r.products.iter().map(|b| (a.sp, b.sp)));
        }
    }
    // Activation from one part of the network to another (a kinase cascade) puts
    // the part that is activated below. Within one connected pathway, and for
    // inhibition (usually feedback), regulation does not move anything.
    let signals: Vec<(usize, usize)> = m
        .regulations
        .iter()
        .zip(signals(m))
        .filter(|(_, is)| *is)
        .map(|(g, _)| (g.sp, g.rxn)) // regulator, reaction
        .collect();
    let mut group_edges: Vec<_> = edges.iter().map(|&(a, b)| (group[block_of[a]], group[block_of[b]])).collect();
    for &(sp, ri) in &signals {
        let upstream = regulator_upstream(m, &chains, ri, flow);
        for q in &m.reactions[ri].reactants {
            let (a, b) = (group[block_of[sp]], group[block_of[q.sp]]);
            group_edges.push(if upstream { (a, b) } else { (b, a) });
        }
    }
    let group_rank = rank_groups(nb, &group_edges);
    let rank: Vec<usize> = (0..nb).map(|b| group_rank[group[b]]).collect();
    for (ids, pos) in &same_cross {
        for (i, a) in ids.iter().enumerate() {
            if ids[..i].iter().any(|b| rank[*a] == rank[*b]) {
                let id = &m.species[blocks[*a].members[0].0].id;
                let what = if flow.vertical() { "column" } else { "row" };
                let msg = format!("cannot align '{id}' in a {what}: it is level with another species in the list");
                return Err(vec![Diag::new(*pos, msg)]);
            }
        }
    }
    let mut ranks: Vec<Vec<usize>> = vec![vec![]; rank.iter().max().map_or(0, |r| r + 1)];
    (0..nb).for_each(|b| ranks[rank[b]].push(b));

    // Positions along the flow.
    let widest_cof = nodes[ns..].iter().map(|n| flow.half(&n.rect).0).fold(0.0, f64::max);
    let base_gap = RANK_GAP + if flow.vertical() { 0.0 } else { (4.0 * widest_cof - 50.0).clamp(0.0, 80.0) };
    let mut along = vec![0.0; ranks.len()];
    let mut edge = 0.0;
    for (i, row) in ranks.iter().enumerate().filter(|(_, row)| !row.is_empty()) {
        let half = row.iter().map(|b| blocks[*b].half_along).fold(0.0, f64::max);
        along[i] = edge + half;
        // More room below this rank if a reaction that crosses the gap has many cofactors.
        let crowd = extra_cofactors(m, |r| {
            let on = |list: &[Part], f: fn(usize, usize) -> bool| list.iter().any(|q| f(rank[block_of[q.sp]], i));
            let (le, gt) = (|a, b| a <= b, |a, b| a > b);
            (on(&r.reactants, le) && on(&r.products, gt)) || (on(&r.reactants, gt) && on(&r.products, le))
        });
        edge += 2.0 * half + base_gap + 36.0 * crowd;
    }

    // Positions across the flow: repeatedly pull blocks towards their neighbors.
    let sep = |a: usize, b: usize| {
        let side = blocks[a].members.iter().chain(&blocks[b].members).any(|(s, _)| has_side(*s));
        let linked = edges.iter().any(|&(x, y)| {
            let e = (block_of[x], block_of[y]);
            e == (a, b) || e == (b, a)
        });
        let gap = CROSS_GAP + if side { SIDE_GAP } else { 0.0 };
        blocks[a].half_across + blocks[b].half_across + if linked { gap.max(RANK_GAP) } else { gap }
    };
    let offset = |s: usize| {
        let b = &blocks[block_of[s]];
        b.members.iter().find(|q| q.0 == s).map_or(0.0, |q| q.1.dot(flow.across))
    };
    let mut pulls: Vec<Vec<(usize, f64)>> = vec![vec![]; nb]; // neighbor, offset difference
    for r in &m.reactions {
        for a in &r.reactants {
            for b in &r.products {
                let (x, y) = (block_of[a.sp], block_of[b.sp]);
                if rank[x] == rank[y] {
                    continue;
                }
                // A species that joins a step of a cycle lines up between the cycle
                // member on its own side of the reaction and the middle of the step.
                let toward = |far: usize, own_side: &[Part]| {
                    match own_side.iter().find(|q| block_of[q.sp] == block_of[far]) {
                        Some(near) => offset(near.sp) * 0.75 + offset(far) * 0.25,
                        None => offset(far),
                    }
                };
                let diff = toward(b.sp, &r.reactants) - toward(a.sp, &r.products);
                pulls[x].push((y, diff));
                pulls[y].push((x, -diff));
            }
        }
    }
    // An activator lines up with the middle of the reaction it activates.
    for &(sp, ri) in &signals {
        let r = &m.reactions[ri];
        let (x, y) = (block_of[sp], block_of[r.reactants[0].sp]);
        if rank[x] != rank[y] {
            let ends: Vec<f64> = r.reactants.iter().chain(&r.products).map(|q| offset(q.sp)).collect();
            let diff = ends.iter().sum::<f64>() / ends.len() as f64 - offset(sp);
            pulls[x].push((y, diff));
            pulls[y].push((x, -diff));
        }
    }
    // Reactions that skip ranks should not bend the backbone, so they only count
    // for a block that has nothing nearer.
    for b in 0..nb {
        let near = |o: usize| rank[o].abs_diff(rank[b]) == 1;
        if pulls[b].iter().any(|q| near(q.0)) {
            pulls[b].retain(|q| near(q.0));
        }
    }
    // A chain is a run of single species, each the only neighbor of the next.
    // Its members share one target, which keeps the backbone straight.
    let only = |b: usize, later: bool| {
        let mut v: Vec<usize> = pulls[b].iter().map(|q| q.0).filter(|o| (rank[*o] > rank[b]) == later).collect();
        v.sort();
        v.dedup();
        if v.len() == 1 { Some(v[0]) } else { None }
    };
    let mut chain: Vec<usize> = (0..nb).collect();
    for &b in ranks.iter().flatten() {
        if let Some(o) = only(b, false) {
            if only(o, true) == Some(b) && blocks[b].members.len() == 1 && blocks[o].members.len() == 1 {
                chain[b] = chain[o];
            }
        }
    }
    // Chains that run side by side keep one distance along their whole length.
    let sep = |a: usize, b: usize| {
        let mut most: f64 = 0.0;
        for x in (0..nb).filter(|x| chain[*x] == chain[a]) {
            for y in (0..nb).filter(|y| *y != x && chain[*y] == chain[b] && rank[*y] == rank[x]) {
                most = most.max(sep(x, y));
            }
        }
        most
    };
    let mut cross = vec![0.0; nb];
    for row in &ranks {
        let mut x = 0.0;
        for (i, &b) in row.iter().enumerate() {
            if i > 0 {
                x += sep(row[i - 1], b);
            }
            cross[b] = x;
        }
        row.iter().for_each(|b| cross[*b] -= x / 2.0);
    }
    const SWEEPS: usize = 60;
    for sweep in 0..SWEEPS {
        for step in 0..ranks.len() {
            let i = if sweep % 2 == 0 { step } else { ranks.len() - 1 - step };
            let target = |b: usize| {
                let mates = || (0..nb).filter(|x| chain[*x] == chain[b]);
                let outside: Vec<f64> = mates()
                    .flat_map(|x| pulls[x].iter().filter(|(o, _)| chain[*o] != chain[b]))
                    .map(|(o, d)| cross[*o] + d)
                    .collect();
                if outside.is_empty() {
                    mates().map(|x| cross[x]).sum::<f64>() / mates().count() as f64
                } else {
                    outside.iter().sum::<f64>() / outside.len() as f64
                }
            };
            let row = &mut ranks[i];
            let mut want: Vec<(usize, f64, f64)> = Vec::new(); // block, position, weight
            for &b in row.iter() {
                want.push(match same_cross.iter().find(|(ids, _)| ids.contains(&b)) {
                    Some((ids, _)) => (b, ids.iter().map(|b| target(*b)).sum::<f64>() / ids.len() as f64, 1e6),
                    None => (b, target(b), 1.0),
                });
            }
            if sweep < SWEEPS / 2 {
                want.sort_by(|a, b| a.1.total_cmp(&b.1));
                // Aligned species keep the order in which they were listed.
                for ids in &same_rank {
                    let slots: Vec<usize> = (0..want.len()).filter(|k| ids.contains(&want[*k].0)).collect();
                    if slots.len() == ids.len() {
                        let listed: Vec<_> =
                            ids.iter().map(|b| *want.iter().find(|w| w.0 == *b).unwrap()).collect();
                        slots.iter().zip(listed).for_each(|(k, w)| want[*k] = w);
                    }
                }
            }
            *row = want.iter().map(|w| w.0).collect();
            let pos: Vec<f64> = want.iter().map(|w| w.1).collect();
            let weight: Vec<f64> = want.iter().map(|w| w.2).collect();
            let gaps: Vec<f64> = row.windows(2).map(|q| sep(q[0], q[1])).collect();
            row.iter().zip(spread(&pos, &weight, &gaps)).for_each(|(b, x)| cross[*b] = x);
        }
    }
    // The sweeps only approach a shared position; make it exact.
    for (ids, _) in &same_cross {
        let mean = ids.iter().map(|b| cross[*b]).sum::<f64>() / ids.len() as f64;
        ids.iter().for_each(|b| cross[*b] = mean);
    }

    for (b, block) in blocks.iter().enumerate() {
        for &(s, off) in &block.members {
            nodes[s].rect.c = flow.along * along[rank[b]] + flow.across * cross[b] + off;
            nodes[s].placed = true;
        }
    }
    // The origin is the top left corner of the main species.
    let main: Vec<Rect> = nodes[..ns].iter().filter(|n| n.placed).map(|n| n.rect).collect();
    let x0 = main.iter().map(|r| r.c.x - r.hw).fold(f64::MAX, f64::min);
    let y0 = main.iter().map(|r| r.c.y - r.hh).fold(f64::MAX, f64::min);
    nodes[..ns].iter_mut().for_each(|n| n.rect.c = n.rect.c - p(x0, y0));
    Ok(())
}

fn relative(rel: Relation, target: Rect, own: &Rect, by: Option<f64>) -> P {
    let (dir, size) = match rel {
        Relation::LeftOf => (p(-1.0, 0.0), target.hw + own.hw),
        Relation::RightOf => (p(1.0, 0.0), target.hw + own.hw),
        Relation::Above => (p(0.0, -1.0), target.hh + own.hh),
        Relation::Below => (p(0.0, 1.0), target.hh + own.hh),
    };
    target.c + dir * by.unwrap_or(size + PLACE_GAP)
}

/// Indices of the nodes that show a species.
fn nodes_of(m: &Model, nodes: &[Node], sp: usize) -> Vec<usize> {
    if m.species[sp].main {
        vec![sp]
    } else {
        (m.species.len()..nodes.len()).filter(|i| nodes[*i].sp == sp).collect()
    }
}

/// Step 2. With `junctions`, places copies; without, places main species.
fn apply_places(m: &Model, nodes: &mut [Node], junctions: Option<&[Junction]>) -> Result<(), Vec<Diag>> {
    let mut errs = Vec::new();
    let mut todo: Vec<&model::Place> =
        m.places.iter().filter(|q| m.species[q.sp].main == junctions.is_none()).collect();
    // Anything still to be placed cannot serve as a target yet.
    for q in &todo {
        nodes_of(m, nodes, q.sp).into_iter().for_each(|i| nodes[i].placed = false);
    }
    while !todo.is_empty() {
        let before = todo.len();
        let mut later = Vec::new();
        for q in todo {
            let id = &m.species[q.sp].id;
            let own = nodes_of(m, nodes, q.sp);
            if own.len() != 1 {
                let n = own.len();
                let msg = format!("'{id}' is drawn {n} times, so 'place' cannot tell which one to move");
                errs.push(Diag::new(q.pos, msg));
                continue;
            }
            let own = own[0];
            let (rel, target, by) = match &q.how {
                How::At(x, y) => {
                    nodes[own].rect.c = p(*x, *y);
                    nodes[own].placed = true;
                    continue;
                }
                How::Relative { rel, target, by } => (*rel, *target, *by),
            };
            let target = match (target, junctions) {
                (Item::Reaction(r), Some(js)) => Rect { c: js[r].j, hw: 0.0, hh: 0.0 },
                (Item::Species(t), _) if junctions.is_some() || m.species[t].main => {
                    let there = nodes_of(m, nodes, t);
                    if there.len() != 1 {
                        let msg = format!("'{id}' cannot be placed next to '{}', which is drawn several times", m.species[t].id);
                        errs.push(Diag::new(q.pos, msg));
                        continue;
                    }
                    if !nodes[there[0]].placed {
                        later.push(q);
                        continue;
                    }
                    nodes[there[0]].rect
                }
                _ => {
                    let msg = format!("'{id}' takes part in a main reaction, so it can only be placed next to another such species");
                    errs.push(Diag::new(q.pos, msg));
                    continue;
                }
            };
            nodes[own].rect.c = relative(rel, target, &nodes[own].rect, by);
            nodes[own].placed = true;
        }
        if later.len() == before {
            for q in later {
                let id = &m.species[q.sp].id;
                let msg = format!("the position of '{id}' depends on itself, or on a copy that is positioned automatically");
                errs.push(Diag::new(q.pos, msg));
            }
            break;
        }
        todo = later;
    }
    if errs.is_empty() { Ok(()) } else { Err(errs) }
}

fn distinct(parts: &[Part]) -> Vec<usize> {
    let mut v: Vec<usize> = Vec::new();
    for q in parts {
        if !v.contains(&q.sp) {
            v.push(q.sp);
        }
    }
    v
}

fn mean(pts: &[P]) -> P {
    pts.iter().fold(P::default(), |a, b| a + *b) * (1.0 / pts.len() as f64)
}

fn reaction_style(m: &Model, ri: usize) -> Style {
    m.styles.by_reaction.get(&ri).cloned().unwrap_or_default().over(&m.styles.reactions)
}

/// The style of regulation `g`: its own (if named), then its reaction's colors,
/// then the `regulations` group. `route` and `via` come only from the regulation
/// or the group, since on a reaction `route` is about the reaction itself.
fn regulation_style(m: &Model, g: usize) -> Style {
    let own = m.styles.by_regulation.get(&g).cloned().unwrap_or_default();
    let rxn = m.styles.by_reaction.get(&m.regulations[g].rxn).cloned().unwrap_or_default();
    let group = &m.styles.regulations;
    let style = own.clone().over(&rxn).over(group).over(&m.styles.reactions);
    Style { route: own.route.or(group.route), via: own.via.or(group.via), ..style }
}

/// Does a path between `a` and `b` go around the given side?
fn goes_via(pts: &[P], a: P, b: P, side: model::Side) -> bool {
    use model::Side::*;
    match side {
        Left => pts.iter().any(|q| q.x < a.x.min(b.x) - 8.0),
        Right => pts.iter().any(|q| q.x > a.x.max(b.x) + 8.0),
        Above => pts.iter().any(|q| q.y < a.y.min(b.y) - 8.0),
        Below => pts.iter().any(|q| q.y > a.y.max(b.y) + 8.0),
    }
}

/// A path through `pts` with small rounded corners.
fn rounded(pts: &[P]) -> Vec<Cubic> {
    let mut out = Vec::new();
    let mut from = pts[0];
    for w in pts.windows(3) {
        let (u, v) = ((w[1] - w[0]).unit_or(p(1.0, 0.0)), (w[2] - w[1]).unit_or(p(1.0, 0.0)));
        let r = f64::min(8.0, f64::min((w[1] - w[0]).len(), (w[2] - w[1]).len()) * 0.4);
        let (a, b) = (w[1] - u * r, w[1] + v * r);
        out.push(Cubic::line(from, a));
        out.push(Cubic(a, a + u * (r * 0.55), b - v * (r * 0.55), b));
        from = b;
    }
    out.push(Cubic::line(from, pts[pts.len() - 1]));
    out
}

/// Corner points of a straight-line regulation from box `r` (node `node`) to a
/// junction: one corner if the box is off to the side, else out, along and back in.
/// With `one_side`, the line may only arrive from the `first` side (the outside of
/// an arc of a modification cycle).
fn straight_route(
    r: Rect,
    node: usize,
    at: &Junction,
    first: f64,
    one_side: bool,
    via: Option<model::Side>,
    end_at: Option<f64>,
    stop: f64,
    world: &World,
) -> (Vec<P>, f64, bool) {
    // Segments are horizontal and vertical even if the reaction is slanted.
    let snap = |v: P| if v.x.abs() > v.y.abs() { p(v.x.signum(), 0.0) } else { p(0.0, v.y.signum()) };
    let mut options = Vec::new();
    let sides: &[f64] = if one_side { &[first] } else { &[first, -first] };
    let mut around = Vec::new();
    for (k, &side) in sides.iter().enumerate() {
        let n = snap(at.d.normal() * side);
        let along = p(n.y.abs(), n.x.abs());
        // Where the line may end beside the middle of the reaction, unless its
        // place was given (see `spread`).
        let slides = match end_at {
            Some(at) => vec![at],
            None => vec![0.0, -12.0, 12.0],
        };
        for (i, slide) in slides.into_iter().enumerate() {
            let end = at.j + along * slide;
            let v = r.c - end;
            let (out, level) = (v.dot(n), v.dot(along));
            let tip = end + n * stop;
            let mut add = |pts: Vec<P>, extra: f64| options.push((pts, extra + k as f64 + i as f64 * 0.4));
            if out > r.reach(n) + stop + 15.0 {
                if level.abs() < 1.0 {
                    add(vec![r.c, tip], 0.0);
                } else if level.abs() > r.reach(along) + 10.0 {
                    add(vec![r.c, end + n * out, tip], 0.0);
                }
            }
            for step in 0..20 {
                let lane = f64::max(out + r.reach(n), stop) + 24.0 + 15.0 * step as f64;
                let corner = end + n * lane;
                // Leaving the box off center separates this line from one already there.
                for (shift, extra) in [(0.0, 0.0), (7.0, 0.4), (-7.0, 0.4)] {
                    let start = r.c + along * shift;
                    let extra = 1.0 + step as f64 * 0.15 + extra;
                    add(vec![start, corner + along * (level + shift), corner, tip], extra);
                }
            }
            // Around the outside: leave the box sideways, run beside the figure to
            // the far side of the reaction, and come in from there. A coarse grid,
            // only for the line that ends in the middle, and only used if no
            // ordinary route is clean.
            let mut add = |pts: Vec<P>, extra: f64| around.push((pts, extra + k as f64));
            for dir in [-1.0, 1.0].into_iter().filter(|_| i == 0) {
                for col in 0..6 {
                    let column = r.c + along * (dir * (r.reach(along) + 20.0 + 30.0 * col as f64));
                    for step in 0..6 {
                        let corner = end + n * (stop + 24.0 + 25.0 * step as f64);
                        let turn = column + n * (corner - column).dot(n);
                        let extra = 2.0 + col as f64 * 0.15 + step as f64 * 0.15;
                        add(vec![r.c, column, turn, corner, tip], extra);
                    }
                }
            }
        }
    }
    let measure = |pts: &Vec<P>| pts.windows(2).map(|w| world.line_cost(w[0], w[1], &[node])).sum::<f64>();
    // With `via`, only paths that go around that side are considered, if any do.
    let mut via_ok = true;
    if let Some(side) = via {
        let keep = |list: &mut Vec<(Vec<P>, f64)>| list.retain(|(pts, _)| goes_via(pts, r.c, at.j, side));
        let (mut o, mut a) = (options.clone(), around.clone());
        keep(&mut o);
        keep(&mut a);
        if o.is_empty() && a.is_empty() {
            via_ok = false;
        } else {
            // A path around the side is what was asked for: try those together.
            o.extend(a);
            let pts = best_bounded(o, measure);
            let cost = measure(&pts);
            return (pts, cost, true);
        }
    }
    let pts = best_bounded(options, measure);
    let cost = measure(&pts);
    if cost < 6.0 || around.is_empty() {
        return (pts, cost, via_ok);
    }
    let other = best_bounded(around, measure);
    let other_cost = measure(&other);
    if other_cost + 2.0 < cost { (other, other_cost, via_ok) } else { (pts, cost, via_ok) }
}

fn is_double(m: &Model, ri: usize) -> bool {
    reaction_style(m, ri).double_arrow.unwrap_or(m.reactions[ri].reversible)
}

/// Step 3: the junction and the main curves of one reaction.
fn route(m: &Model, nodes: &[Node], flow: &Flow, ri: usize, world: &World, taken: &[Junction]) -> (Junction, Vec<Edge>) {
    let r = &m.reactions[ri];
    let (from, to) = (distinct(&r.reactants), distinct(&r.products));
    let at = |s: &usize| nodes[*s].rect.c;
    let centers = |list: &[usize]| list.iter().map(at).collect::<Vec<P>>();
    let own: Vec<usize> = from.iter().chain(&to).copied().collect();
    let tail = if is_double(m, ri) { Tip::Arrow } else { Tip::None };
    let clip = |c: Cubic, s: usize| c.leave_rect(nodes[s].rect.grow(ARROW_GAP));
    let edge_in = |c: Cubic, s: usize| Edge { path: vec![clip(c, s)], regulation: None, rxn: ri, tail, head: Tip::None };
    let edge_out =
        |c: Cubic, s: usize| Edge { path: vec![clip(c.rev(), s).rev()], regulation: None, rxn: ri, tail: Tip::None, head: Tip::Arrow };

    // Source or sink: a free end, in the least crowded direction.
    if from.is_empty() || to.is_empty() {
        let source = from.is_empty();
        let ends = if source { &to } else { &from };
        let c = mean(&centers(ends));
        let sign = if source { -1.0 } else { 1.0 };
        let options = [flow.along * sign, flow.across * sign, flow.across * -sign, flow.along * -sign];
        let (out, free, j) = best(options.into_iter().enumerate().map(|(i, out)| {
            let reach = ends.iter().map(|s| nodes[*s].rect.reach(out)).fold(0.0, f64::max);
            let (j, free) = (c + out * (reach + 40.0), c + out * (reach + 80.0));
            ((out, free, j), world.curve_cost(&Cubic::line(c, free), &own) + i as f64 * 0.1)
        }));
        let d = out * sign;
        let mut edges = Vec::new();
        for s in ends {
            let k = (at(s) - j).len() * 0.4;
            edges.push(if source {
                edge_out(Cubic(j, j + d * k, at(s) - d * k, at(s)), *s)
            } else {
                edge_in(Cubic(at(s), at(s) + d * k, j - d * k, j), *s)
            });
        }
        edges.push(if source {
            Edge { path: vec![Cubic::line(free, j)], regulation: None, rxn: ri, tail, head: Tip::None }
        } else {
            Edge { path: vec![Cubic::line(j, free)], regulation: None, rxn: ri, tail: Tip::None, head: Tip::Arrow }
        });
        return (Junction { j, d, outward: None }, edges);
    }

    // Between neighbors on a cycle: follow the circle.
    for c in &m.cycles {
        let n = c.members.len();
        let idx = |list: &[usize]| list.iter().find_map(|s| c.members.iter().position(|q| q == s));
        let (Some(a), Some(b)) = (idx(&from), idx(&to)) else { continue };
        let forward = (a + 1) % n == b;
        if !forward && (b + 1) % n != a {
            continue;
        }
        let center = mean(&centers(&c.members));
        let (pa, pb) = (at(&c.members[a]), at(&c.members[b]));
        let turn = if c.clockwise == forward { 1.0 } else { -1.0 };
        let rotate = |v: P, a: f64| p(v.x * a.cos() - v.y * a.sin(), v.x * a.sin() + v.y * a.cos());
        let step = PI / n as f64;
        let j = center + rotate(pa - center, turn * step);
        // Direction of travel at a point on the circle.
        let tangent = |q: P| rotate(q - center, turn * PI / 2.0).unit_or(flow.along);
        let d = tangent(j);
        let k = (pa - center).len() * 4.0 / 3.0 * (step / 4.0).tan();
        let outward = if d.normal().dot(j - center) > 0.0 { 1.0 } else { -1.0 };
        let mut edges = Vec::new();
        for s in &from {
            let q = at(s);
            edges.push(edge_in(
                if *s == c.members[a] {
                    Cubic(q, q + tangent(q) * k, j - d * k, j)
                } else {
                    Cubic(q, q + flow.along * ((j - q).dot(flow.along) * 0.6), j - d * 40.0, j)
                },
                *s,
            ));
        }
        for s in &to {
            let q = at(s);
            edges.push(edge_out(
                if *s == c.members[b] {
                    Cubic(j, j + d * k, pb - tangent(pb) * k, pb)
                } else {
                    Cubic(j, j + d * 40.0, q + flow.along * ((j - q).dot(flow.along) * 0.6), q)
                },
                *s,
            ));
        }
        return (Junction { j, d, outward: Some(outward) }, edges);
    }

    // A transfer between modification cycles, such as XP + Y => X + YP: each move
    // is an arc that bulges towards the middle, and a link joins the two arcs.
    let steps = cycle_steps(m, ri);
    let covered = own.iter().all(|s| steps.iter().any(|&(a, b)| a == *s || b == *s));
    if steps.len() >= 2 && covered {
        let middle = mean(&centers(&own));
        let mut apexes = Vec::new();
        let mut edges = Vec::new();
        for &(sa, sb) in &steps {
            let (qa, qb) = (at(&sa), at(&sb));
            let u = (qb - qa).unit_or(flow.across);
            let mut n = u.normal();
            if n.dot(middle - (qa + qb) * 0.5) < 0.0 {
                n = n * -1.0;
            }
            let apex = (qa + qb) * 0.5 + n * BOW;
            let l = (apex - qa).len();
            let first = Cubic(qa, qa + (apex - qa) * 0.3 + n * (BOW * 0.3), apex - u * (l * 0.45), apex);
            let second = Cubic(apex, apex + u * (l * 0.45), qb + (apex - qb) * 0.3 + n * (BOW * 0.3), qb);
            edges.push(edge_in(first, sa));
            edges.push(edge_out(second, sb));
            apexes.push(apex);
        }
        let j = mean(&apexes);
        for w in apexes.windows(2) {
            edges.push(Edge { path: vec![Cubic::line(w[0], w[1])], regulation: None, rxn: ri, tail: Tip::None, head: Tip::None });
        }
        let d = (apexes[apexes.len() - 1] - apexes[0]).unit_or(flow.along).normal();
        return (Junction { j, d, outward: None }, edges);
    }

    let a = mean(&centers(&from));
    // A species on both sides (autocatalysis) says nothing about the direction.
    let new: Vec<P> = to.iter().filter(|s| !from.contains(s)).map(at).collect();
    let b = if new.is_empty() { a + flow.along * 100.0 } else { mean(&new) };
    let simple = from.len() == 1 && to.len() == 1 && from != to;
    let pair = paired(m, ri);
    let mut d = (b - a).unit_or(flow.along);
    let mut mid = (a + b) * 0.5;
    if !simple {
        let run = (b - a).dot(flow.along);
        if run.abs() > 40.0 {
            // A branched reaction runs straight along the flow at its junction,
            // in line with the side that has a single species.
            d = flow.along * run.signum();
            let anchor = match (from.len(), to.len()) {
                (1, _) => a,
                (_, 1) => b,
                _ => mid,
            };
            mid = mid + flow.across * (anchor - mid).dot(flow.across);
        }
    }
    // Bend around anything in the way.
    let nrm = d.normal();
    let build = |off: f64| {
        let j = mid + nrm * off;
        let mut v = Vec::new();
        for s in from.iter().chain(&to) {
            let (q, l) = (at(s), (j - at(s)).len());
            // Curves are built from the species to J, then reversed for products.
            let half = |sign: f64| {
                if simple && off == 0.0 {
                    return Cubic::line(q, j);
                }
                let c1 = if off != 0.0 {
                    q + (j - q) * 0.3 + nrm * (off * 0.3)
                } else {
                    q + d * (sign * l * 0.45)
                };
                Cubic(q, c1, j - d * (sign * l * 0.45), j)
            };
            let product = v.len() >= from.len();
            v.push(if product { edge_out(half(-1.0).rev(), *s) } else { edge_in(half(1.0), *s) });
        }
        (Junction { j, d, outward: pair.then_some(1.0) }, v)
    };
    let offsets: &[f64] = if pair {
        // The two reactions of a pair run in opposite directions, so the same
        // offset puts them on opposite sides.
        &[BOW, BOW + 20.0, BOW + 45.0, BOW + 80.0]
    } else {
        &[0.0, 55.0, -55.0, 95.0, -95.0, 140.0, -140.0, 200.0, -200.0, 270.0, -270.0]
    };
    let crowded = |j: P| taken.iter().filter(|t| (t.j - j).len() < 30.0).count() as f64 * 50.0;
    let curved = |off: f64| {
        let cand = build(off);
        let cost: f64 = cand.1.iter().flat_map(|e| &e.path).map(|c| world.curve_cost(c, &own)).sum();
        let cost = cost + crowded(cand.0.j) + off.abs() * 0.02;
        (cand, cost)
    };
    if reaction_style(m, ri).route != Some(model::Route::Straight) {
        return best(offsets.iter().copied().map(curved));
    }

    // Straight: the direct way if it is free, else out to a lane beside the
    // pathway, along it, and back in.
    let run = (b - a).dot(flow.along);
    let d = if run.abs() > 40.0 { flow.along * run.signum() } else { flow.across * (b - a).dot(flow.across).signum() };
    let mut options = vec![curved(0.0)];
    for (k, side) in [1.0, -1.0].into_iter().enumerate() {
        let n = d.normal() * side;
        let edge = own.iter().map(|s| at(s).dot(n) + nodes[*s].rect.reach(n)).fold(f64::MIN, f64::max);
        for step in 0..20 {
            let lane = edge + 24.0 + 15.0 * step as f64;
            let j = d * mid.dot(d) + n * lane;
            // Leaving a box off center separates this line from one already there.
            for (i, (out, back)) in [(0.0, 0.0), (7.0, 0.0), (0.0, -7.0), (7.0, -7.0)].into_iter().enumerate() {
                let mut cost = crowded(j) + k as f64 + step as f64 * 0.15 + i as f64 * 0.4;
                let mut edges = Vec::new();
                for (i, s) in own.iter().enumerate() {
                    let product = i >= from.len();
                    let q = at(s) + d * if product { back } else { out };
                    let corner = d * q.dot(d) + n * lane;
                    cost += world.line_cost(q, corner, &own) + world.line_cost(corner, j, &own);
                    let mut path = rounded(&[q, corner, j]);
                    path[0] = clip(path[0], *s);
                    edges.push(if product {
                        let path = path.iter().rev().map(|c| c.rev()).collect();
                        Edge { path, regulation: None, rxn: ri, tail: Tip::None, head: Tip::Arrow }
                    } else {
                        Edge { path, regulation: None, rxn: ri, tail, head: Tip::None }
                    });
                }
                options.push(((Junction { j, d, outward: Some(side) }, edges), cost));
            }
        }
    }
    best(options)
}

struct Cofactor {
    node: usize,
    rxn: usize,
    input: bool,
}

/// Step 4a. All cofactors of a reaction go on the same side, inputs before J and
/// outputs after. Returns the side used by each reaction (0 for none).
fn place_cofactors(
    m: &Model,
    nodes: &mut [Node],
    cofactors: &[Cofactor],
    junctions: &[Junction],
    world: &mut World,
    edges: &mut Vec<Edge>,
) -> Vec<f64> {
    let mut sides = vec![0.0; m.reactions.len()];
    for (ri, &Junction { j, d, outward }) in junctions.iter().enumerate() {
        let spread = reaction_style(m, ri).spread.unwrap_or(24.0);
        let mine: Vec<&Cofactor> = cofactors.iter().filter(|c| c.rxn == ri).collect();
        if mine.is_empty() {
            continue;
        }
        let mut options = Vec::new();
        for (k, side) in [1.0, -1.0].into_iter().enumerate() {
            for (l, extra) in [0.0, 18.0, 40.0].into_iter().enumerate() {
                let n = d.normal() * side;
                let mut spots = Vec::new();
                let mut used = [0.0, 0.0];
                for c in &mine {
                    let r = nodes[c.node].rect;
                    let half = r.hw * d.x.abs() + r.hh * d.y.abs();
                    let out = r.hw * n.x.abs() + r.hh * n.y.abs();
                    let u = &mut used[usize::from(c.input)];
                    let along = if *u == 0.0 { f64::max(spread, half + 8.0) } else { *u + half + 6.0 };
                    *u = along + half;
                    let sign = if c.input { -1.0 } else { 1.0 };
                    spots.push(Rect { c: j + d * (sign * along) + n * (34.0 + extra + out), ..r });
                }
                let mut cost = k as f64 * 0.5 + l as f64 * 0.6;
                if outward.is_some_and(|o| o != side) {
                    cost += 6.0;
                }
                for (s, c) in spots.iter().zip(&mine) {
                    if !nodes[c.node].placed {
                        cost += world.rect_cost(*s) + world.curve_cost(&Cubic::line(s.c, j + n * 8.0), &[]);
                    }
                }
                options.push(((side, spots), cost));
            }
        }
        let (side, spots) = best(options);
        sides[ri] = side;
        // The arc reads as "in, then out", also for a reversible reaction, unless
        // the script asks for double arrows.
        let tail = if reaction_style(m, ri).double_arrow == Some(true) { Tip::Arrow } else { Tip::None };
        for (s, c) in spots.iter().zip(&mine) {
            let node = &mut nodes[c.node];
            if !node.placed {
                node.rect = *s;
                node.placed = true;
                world.rects.push((c.node, node.rect));
            }
            let r = node.rect;
            let sign = if c.input { -1.0 } else { 1.0 };
            let v = r.c - j;
            let n = d.normal() * d.normal().dot(v).signum();
            let start = j + d * (sign * f64::min(v.len() * 0.5, 30.0));
            let curve = Cubic(r.c, r.c - n * (v.dot(n) * 0.5), start, j).leave_rect(r.grow(2.0));
            world.add_curve(&curve);
            edges.push(if c.input {
                Edge { path: vec![curve], regulation: None, rxn: ri, tail, head: Tip::None }
            } else {
                Edge { path: vec![curve.rev()], regulation: None, rxn: ri, tail: Tip::None, head: Tip::Arrow }
            });
        }
    }
    sides
}

/// Step 4b. `regulators[g]` is the node of regulation `g`.
fn place_regulators(
    m: &Model,
    nodes: &mut [Node],
    regulators: &[usize],
    junctions: &[Junction],
    cof_side: &[f64],
    world: &mut World,
    edges: &mut Vec<Edge>,
    warnings: &mut Vec<String>,
) {
    let chains = modification_chains(m);
    let chain_of = |s: usize| chains.iter().position(|c| c.contains(&s));
    let is_signal: Vec<bool> = signals(m)
        .into_iter()
        .zip(&m.regulations)
        .map(|(is, g)| {
            let r = &m.reactions[g.rxn];
            let other_row = chain_of(g.sp).is_some()
                && r.reactants.iter().chain(&r.products).all(|q| chain_of(q.sp).is_some_and(|c| Some(c) != chain_of(g.sp)));
            is || (g.activates && other_row)
        })
        .collect();
    // With `spread`, the lines from species in the pathway that regulate one
    // reaction end at evenly spaced points across the middle, in the order of
    // where they come from.
    let mut end_slot: Vec<Option<f64>> = vec![None; m.regulations.len()];
    for (ri, junction) in junctions.iter().enumerate() {
        let Some(spread) = reaction_style(m, ri).spread else { continue };
        let mut mine: Vec<(usize, f64)> = (0..m.regulations.len())
            .filter(|g| m.regulations[*g].rxn == ri && m.species[m.regulations[*g].sp].main)
            .map(|g| (g, (nodes[regulators[g]].rect.c - junction.j).dot(junction.d)))
            .collect();
        if mine.len() < 2 {
            continue;
        }
        mine.sort_by(|a, b| a.1.total_cmp(&b.1));
        let reach = (spread - 14.0).max(8.0) * 0.6;
        let k = mine.len() as f64 - 1.0;
        for (i, (g, _)) in mine.into_iter().enumerate() {
            end_slot[g] = Some(-reach + 2.0 * reach * i as f64 / k);
        }
    }
    // Fixed copies first, then free copies, then species in the main flow.
    let mut order: Vec<usize> = (0..regulators.len()).collect();
    order.sort_by_key(|g| (m.species[m.regulations[*g].sp].main, !nodes[regulators[*g]].placed));
    for g in order {
        let (node, reg) = (regulators[g], &m.regulations[g]);
        let Junction { j, d, outward } = junctions[reg.rxn];
        // Prefer the side without cofactors.
        let first = match (cof_side[reg.rxn], outward) {
            // Arcs of a modification cycle: everything comes in from outside.
            (_, Some(o)) if paired(m, reg.rxn) => o,
            (0.0, Some(o)) => o,
            (0.0, None) => -1.0,
            (s, _) => -s,
        };
        if !nodes[node].placed {
            let rect = nodes[node].rect;
            let mut options = Vec::new();
            for (k, side) in [first, -first].into_iter().enumerate() {
                for extra in [0.0, 25.0, 55.0] {
                    for (i, deg) in [0.0f64, 35.0, -35.0, 55.0, -55.0].into_iter().enumerate() {
                        let a = deg.to_radians();
                        let dir = d.normal() * (side * a.cos()) + d * a.sin();
                        let r = Rect { c: j + dir * (44.0 + extra + rect.reach(dir)), ..rect };
                        let cost = world.rect_cost(r)
                            + world.curve_cost(&Cubic::line(r.c, j + dir * 12.0), &[])
                            + k as f64 * 1.5
                            + i as f64 * 0.2
                            + extra * 0.02;
                        options.push((r, cost));
                    }
                }
            }
            nodes[node].rect = best(options);
            nodes[node].placed = true;
            world.rects.push((node, nodes[node].rect));
        }
        let r = nodes[node].rect;
        let v = r.c - j;
        let stop = 8.0;
        let style = regulation_style(m, g);
        let (route, via) = (style.route, style.via);
        let straight = route != Some(model::Route::Curved);
        let describe = || {
            let op = if reg.activates { "-o" } else { "-|" };
            let what = format!("{} {op} {}", m.species[reg.sp].id, m.reactions[reg.rxn].id);
            reg.name.as_ref().map_or(what.clone(), |n| format!("{n} ({what})"))
        };
        // A copy is always joined directly. A signal from elsewhere in the network is
        // direct too, unless a routed line would cross clearly less.
        // The routed line is worked out only when it is needed: it is the slow part.
        let mut routed = None;
        let end_at = end_slot[g];
        let route_it = || straight_route(r, node, &junctions[reg.rxn], first, paired(m, reg.rxn), via, end_at, stop, world);
        // `via` asks for a routed line; `route: direct` for a straight one.
        let direct = !m.species[reg.sp].main
            || route == Some(model::Route::Direct)
            || (is_signal[g] && route.is_none() && via.is_none() && {
                let n = d.normal() * if v.dot(d.normal()) < 0.0 { -1.0 } else { 1.0 };
                let slide = end_at.unwrap_or((v.dot(d) * 0.35).clamp(-13.0, 13.0));
                let line = Cubic::line(r.c, j + n * stop + d * slide).leave_rect(r.grow(2.0));
                let cost = world.curve_cost(&line, &[node]);
                cost < 6.0 || {
                    let (pts, c, _) = route_it();
                    routed = Some(pts);
                    !straight || cost <= c + 4.0
                }
            });
        if direct && via.is_some() && m.species[reg.sp].main {
            warnings.push(format!("'via' is ignored for {}, which is drawn as a direct line", describe()));
        }
        let mut path = if !direct && straight {
            let pts = match routed {
                Some(pts) => pts,
                None => {
                    let (pts, _, via_ok) = route_it();
                    if !via_ok {
                        warnings.push(format!("no route for {} goes around the side asked for with 'via'", describe()));
                    }
                    pts
                }
            };
            rounded(&pts)
        } else if direct {
            let n = d.normal() * if v.dot(d.normal()) < 0.0 { -1.0 } else { 1.0 };
            let slide = end_slot[g].unwrap_or((v.dot(d) * 0.35).clamp(-13.0, 13.0));
            vec![Cubic::line(r.c, j + n * stop + d * slide)]
        } else {
            let lateral = v.dot(d.normal());
            let mut options = Vec::new();
            if lateral.abs() > 50.0 {
                let n = d.normal() * lateral.signum();
                let c = Cubic(r.c, r.c - v * 0.4, j + n * 40.0, j + n * stop);
                options.push((c, world.curve_cost(&c, &[node])));
            }
            for (k, side) in [first, -first].into_iter().enumerate() {
                for w in [60.0, 90.0, 130.0, 180.0, 240.0, 320.0] {
                    let n = d.normal() * side;
                    let out = r.c + n * (w + r.reach(n));
                    let c = Cubic(r.c, out, j + n * (w + n.dot(v).max(0.0)), j + n * stop);
                    options.push((c, world.curve_cost(&c, &[node]) + k as f64 + w * 0.01));
                }
            }
            if let Some(side) = via {
                let fits = |c: &Cubic| goes_via(&c.samples().collect::<Vec<_>>(), r.c, j, side);
                if options.iter().any(|(c, _)| fits(c)) {
                    options.retain(|(c, _)| fits(c));
                } else {
                    warnings.push(format!("no route for {} goes around the side asked for with 'via'", describe()));
                }
            }
            vec![best(options)]
        };
        path[0] = path[0].leave_rect(r.grow(2.0));
        path.iter().for_each(|c| world.add_curve(c));
        let head = if reg.activates { Tip::Circle } else { Tip::Bar };
        edges.push(Edge { path, regulation: Some(g), rxn: reg.rxn, tail: Tip::None, head });
    }
}

/// Step 4c: reaction names and stoichiometries go wherever there is room left.
/// Also returns each label's box with its reaction, so compartments can enclose them.
fn draw_labels(
    m: &Model,
    nodes: &[Node],
    junctions: &[Junction],
    cof_side: &[f64],
    world: &mut World,
    scene: &mut Scene,
) -> Vec<(usize, Rect)> {
    let mut boxes = Vec::new();
    for (ri, r) in m.reactions.iter().enumerate() {
        let Junction { j, d, .. } = junctions[ri];
        let size = reaction_style(m, ri).font.unwrap_or(11.0);
        let hw = text_width(&r.label, size) / 2.0;
        let first = if cof_side[ri] == 0.0 { 1.0 } else { -cof_side[ri] };
        let mut options = Vec::new();
        for (a, side) in [first, -first].into_iter().enumerate() {
            for (b, extra) in [0.0, 8.0, 18.0].into_iter().enumerate() {
                for (c, shift) in [0.0, -14.0, 14.0, -24.0, 24.0].into_iter().enumerate() {
                    let n = d.normal() * side;
                    let out = hw * n.x.abs() + size * 0.5 * n.y.abs();
                    let rect = Rect { c: j + n * (6.0 + extra + out) + d * shift, hw, hh: size * 0.5 };
                    let cost = world.rect_cost(rect) + a as f64 * 0.3 + b as f64 * 0.5 + c as f64 * 0.2;
                    options.push((rect, cost));
                }
            }
        }
        let rect = best(options);
        world.rects.push((NO_NODE, rect));
        boxes.push((ri, rect));
        scene.shapes.push(Shape::Text {
            c: rect.c,
            text: r.label.clone(),
            size,
            fill: "#666666".into(),
            italic: true,
        });
        for q in r.reactants.iter().chain(&r.products) {
            let Some(s) = shown_stoich(q) else { continue };
            let near = nodes[q.sp].rect;
            let v = (j - near.c).unit_or(d);
            let base = near.c + v * (near.reach(v) + 18.0);
            let hw = text_width(s, 11.0) / 2.0;
            let rect = best([1.0, -1.0, 1.6, -1.6].into_iter().enumerate().map(|(i, k)| {
                let rect = Rect { c: base + v.normal() * (k * (hw + 8.0)), hw, hh: 5.5 };
                (rect, world.rect_cost(rect) + i as f64 * 0.1)
            }));
            world.rects.push((NO_NODE, rect));
            boxes.push((ri, rect));
            scene.shapes.push(Shape::Text {
                c: rect.c,
                text: s.clone(),
                size: 11.0,
                fill: INK.into(),
                italic: false,
            });
        }
    }
    boxes
}

pub fn layout(m: &Model) -> Result<Output, Vec<Diag>> {
    let flow = Flow::new(m.direction);
    let ns = m.species.len();

    // The first `ns` nodes are the species themselves; those that are not main
    // are never placed, only their copies are.
    let mut nodes: Vec<Node> =
        (0..ns).map(|s| make_node(m, s, m.species[s].label.clone(), false, None)).collect();
    let mut cofactors: Vec<Cofactor> = Vec::new();
    for (rxn, r) in m.reactions.iter().enumerate() {
        for (list, input) in [(&r.cof_in, true), (&r.cof_out, false)] {
            for part in list {
                let label = &m.species[part.sp].label;
                let text = shown_stoich(part).map_or(label.clone(), |s| format!("{s} {label}"));
                cofactors.push(Cofactor { node: nodes.len(), rxn, input });
                nodes.push(make_node(m, part.sp, text, true, Some(rxn)));
            }
        }
    }
    let mut regulators: Vec<usize> = Vec::new();
    for g in &m.regulations {
        if m.species[g.sp].main {
            regulators.push(g.sp);
        } else {
            regulators.push(nodes.len());
            nodes.push(make_node(m, g.sp, m.species[g.sp].label.clone(), false, Some(g.rxn)));
        }
    }

    place_main(m, &mut nodes, &flow)?;
    apply_places(m, &mut nodes, None)?;
    let mut world = World { solid: (0..nodes.len()).map(|i| i < ns).collect(), ..World::default() };
    world.rects.extend(nodes.iter().enumerate().filter(|(_, n)| n.placed).map(|(i, n)| (i, n.rect)));

    let mut junctions: Vec<Junction> = Vec::new();
    let mut edges: Vec<Edge> = Vec::new();
    for ri in 0..m.reactions.len() {
        let (j, e) = route(m, &nodes, &flow, ri, &world, &junctions);
        e.iter().flat_map(|e| &e.path).for_each(|c| world.add_curve(c));
        junctions.push(j);
        edges.extend(e);
    }
    apply_places(m, &mut nodes, Some(&junctions))?;
    world.rects.extend(nodes.iter().enumerate().skip(ns).filter(|(_, n)| n.placed).map(|(i, n)| (i, n.rect)));
    let cof_side = place_cofactors(m, &mut nodes, &cofactors, &junctions, &mut world, &mut edges);
    let mut warnings = Vec::new();
    place_regulators(m, &mut nodes, &regulators, &junctions, &cof_side, &mut world, &mut edges, &mut warnings);

    let mut scene = Scene::default();
    // Labels are placed first so that compartments can enclose them, but drawn last.
    let mut labels = Scene::default();
    let label_boxes = draw_labels(m, &nodes, &junctions, &cof_side, &mut world, &mut labels);
    draw_compartments(m, &nodes, &edges, &label_boxes, &mut scene, &mut warnings);
    for e in &edges {
        let st = match e.regulation {
            Some(g) => regulation_style(m, g),
            None => reaction_style(m, e.rxn),
        };
        draw_edge(e, st.stroke.as_deref().unwrap_or(INK), st.width.unwrap_or(1.4), &mut scene);
    }
    nodes.iter().filter(|n| n.placed).for_each(|n| draw_node(n, &mut scene));
    scene.shapes.extend(labels.shapes);

    // Say so when something could not be kept apart.
    let placed: Vec<&Node> = nodes.iter().filter(|n| n.placed).collect();
    let name = |n: &Node| match n.rxn {
        Some(r) => format!("{} at {}", m.species[n.sp].id, m.reactions[r].id),
        None => m.species[n.sp].id.clone(),
    };
    for (i, a) in placed.iter().enumerate() {
        for b in placed[..i].iter().filter(|b| a.rect.overlap(&b.rect) > 1.0) {
            warnings.push(format!("{} and {} overlap; try 'place' or 'align'", name(b), name(a)));
        }
    }
    Ok(Output { scene, warnings })
}

fn draw_compartments(
    m: &Model,
    nodes: &[Node],
    edges: &[Edge],
    label_boxes: &[(usize, Rect)],
    scene: &mut Scene,
    warnings: &mut Vec<String>,
) {
    for (ci, name) in m.compartments.iter().enumerate() {
        let inside = |s: usize| m.species[s].compartment == Some(ci);
        // A throwaway scene, only to measure what the outline must enclose.
        let mut part = Scene::default();
        for n in nodes.iter().filter(|n| n.placed && inside(n.sp)) {
            part.shapes.push(Shape::Ellipse { rect: n.rect, fill: String::new(), stroke: String::new(), width: 0.0 });
        }
        if part.shapes.is_empty() {
            continue;
        }
        // Curves and labels count too, when every species of the reaction is inside.
        let enclosed = |ri: usize| {
            let r = &m.reactions[ri];
            [&r.reactants, &r.products, &r.cof_in, &r.cof_out].into_iter().flatten().all(|q| inside(q.sp))
        };
        for e in edges.iter().filter(|e| enclosed(e.rxn)) {
            part.shapes.push(Shape::Curve { curve: e.path.clone(), stroke: String::new(), width: 0.0 });
        }
        for (_, rect) in label_boxes.iter().filter(|(ri, _)| enclosed(*ri)) {
            part.shapes.push(Shape::Ellipse { rect: *rect, fill: String::new(), stroke: String::new(), width: 0.0 });
        }
        let (lo, hi) = part.bounds();
        let (pad, head) = (18.0, 16.0);
        let (lo, hi) = (lo - p(pad, pad + head), hi + p(pad, pad));
        let rect = Rect { c: (lo + hi) * 0.5, hw: (hi.x - lo.x) / 2.0, hh: (hi.y - lo.y) / 2.0 };
        if let Some(n) = nodes.iter().find(|n| n.placed && !inside(n.sp) && rect.overlap(&n.rect) > 0.0) {
            let other = &m.species[n.sp].id;
            warnings.push(format!("compartment '{name}' is not outlined because '{other}' lies among its species"));
            continue;
        }
        let text = m.labels.iter().find(|l| l.0 == *name).map_or(name, |l| &l.1).clone();
        scene.shapes.push(Shape::Box {
            rect,
            radius: 14.0,
            fill: "#FAFAFA".into(),
            stroke: "#AAAAAA".into(),
            width: 1.2,
            dashed: true,
        });
        let c = p(lo.x + 12.0 + text_width(&text, 12.0) / 2.0, lo.y + 14.0);
        scene.shapes.push(Shape::Text { c, text, size: 12.0, fill: "#888888".into(), italic: false });
    }
}

fn draw_edge(e: &Edge, stroke: &str, width: f64, scene: &mut Scene) {
    let size = 6.0 + 2.0 * width;
    let mut curve = e.path.clone();
    let last = curve.len() - 1;
    let mut marks = Vec::new();
    for (tip, at_end) in [(e.head, true), (e.tail, false)] {
        let c = if at_end { curve[last] } else { curve[0].rev() };
        let (end, u) = (c.3, c.end_dir());
        let n = u.normal();
        // How much of the line the mark covers.
        let covered = match tip {
            Tip::None => 0.0,
            Tip::Arrow => {
                let back = end - u * size;
                let points = vec![end, back + n * (size * 0.42), back - n * (size * 0.42)];
                marks.push(Shape::Polygon { points, fill: stroke.into() });
                size * 0.7
            }
            Tip::Bar => {
                let h = 5.0 + width;
                let curve = vec![Cubic::line(end + n * h, end - n * h)];
                marks.push(Shape::Curve { curve, stroke: stroke.into(), width: width * 1.5 });
                0.0
            }
            Tip::Circle => {
                let r = 2.5 + width;
                marks.push(Shape::Circle { c: end - u * r, r, fill: "white".into(), stroke: stroke.into(), width });
                2.0 * r
            }
        };
        if covered > 0.0 {
            let cut = c.rev().leave_circle(end, covered);
            if at_end {
                curve[last] = cut.rev();
            } else {
                curve[0] = cut;
            }
        }
    }
    scene.shapes.push(Shape::Curve { curve, stroke: stroke.into(), width });
    scene.shapes.extend(marks);
}

fn draw_node(n: &Node, scene: &mut Scene) {
    let st = &n.style;
    let (rect, width) = (n.rect, st.width.unwrap());
    let (fill, stroke) = (st.fill.clone().unwrap(), st.stroke.clone().unwrap());
    match st.shape.unwrap() {
        model::Shape::None => {}
        model::Shape::Ellipse => scene.shapes.push(Shape::Ellipse { rect, fill, stroke, width }),
        s => {
            let radius = if s == model::Shape::Rounded { 6.0 } else { 0.0 };
            scene.shapes.push(Shape::Box { rect, radius, fill, stroke, width, dashed: false });
        }
    }
    scene.shapes.push(Shape::Text {
        c: rect.c,
        text: n.text.clone(),
        size: st.font.unwrap(),
        fill: "#111111".into(),
        italic: false,
    });
}
