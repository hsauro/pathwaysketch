//! `collapse complexes`: draw enzyme mechanisms written step by step as one
//! enzyme-catalysed reaction each.
//!
//! A mechanism is a binding step `E + S -> C`, a catalysis step `C -> E + P`, and
//! perhaps a separate unbinding step `C -> E + S`. It is drawn as `S -> P` with E
//! as its enzyme (`E -o`), and the complex C is not drawn. Only the drawing
//! changes: the model and its export keep every step.

use crate::model::{How, Item, Model, Part, Reaction, Regulation};
use std::collections::HashMap;

/// One mechanism, by reaction and species index.
#[derive(Debug, Clone, PartialEq)]
pub struct Mechanism {
    pub binding: usize,
    pub unbinding: Option<usize>,
    pub catalysis: usize,
    pub enzyme: usize,
    pub substrate: usize,
    pub complex: usize,
    pub product: usize,
}

/// The species of a side, if each appears once with stoichiometry 1.
fn plain(parts: &[Part]) -> Option<Vec<usize>> {
    let mut v: Vec<usize> = Vec::new();
    for p in parts {
        let one = p.stoich.as_ref().is_none_or(|s| s.parse::<f64>() == Ok(1.0));
        if !one || v.contains(&p.sp) {
            return None;
        }
        v.push(p.sp);
    }
    Some(v)
}

fn same(a: &[usize], b: &[usize]) -> bool {
    a.len() == b.len() && a.iter().all(|x| b.contains(x))
}

/// The mechanisms that can be collapsed. A complex must take part in nothing
/// but its own steps, and must not be positioned or styled.
pub fn find(m: &Model) -> Vec<Mechanism> {
    let sides: Vec<Option<(Vec<usize>, Vec<usize>)>> =
        m.reactions.iter().map(|r| Some((plain(&r.reactants)?, plain(&r.products)?))).collect();
    let mentions = |sp: usize, r: &Reaction| {
        r.reactants.iter().chain(&r.products).chain(&r.cof_in).chain(&r.cof_out).any(|q| q.sp == sp)
    };
    let positioned = |sp: usize| {
        m.places.iter().any(|p| p.sp == sp || matches!(p.how, How::Relative { target: Item::Species(t), .. } if t == sp))
            || m.aligns.iter().any(|a| a.members.contains(&sp))
            || m.cycles.iter().any(|c| c.members.contains(&sp))
            || m.styles.by_species.contains_key(&sp)
    };
    let mut found: Vec<Mechanism> = Vec::new();
    for (b, side) in sides.iter().enumerate() {
        let Some((reactants, products)) = side else { continue };
        if reactants.len() != 2 || products.len() != 1 {
            continue;
        }
        let complex = products[0];
        if reactants.contains(&complex) || positioned(complex) || m.regulations.iter().any(|g| g.sp == complex) {
            continue;
        }
        // The catalysis step gives back one of the binding partners: the enzyme.
        let catalysis = sides.iter().enumerate().find_map(|(c, side)| {
            let (r, p) = side.as_ref()?;
            if c == b || !same(r, &[complex]) || p.len() != 2 {
                return None;
            }
            let enzyme = *reactants.iter().find(|e| p.contains(e))?;
            let substrate = *reactants.iter().find(|s| **s != enzyme)?;
            let product = *p.iter().find(|x| **x != enzyme)?;
            (product != substrate && product != complex).then_some((c, enzyme, substrate, product))
        });
        let Some((c, enzyme, substrate, product)) = catalysis else { continue };
        // An unbinding step written separately: C -> E + S.
        let unbinding = sides.iter().enumerate().position(|(u, side)| {
            u != b && u != c && side.as_ref().is_some_and(|(r, p)| same(r, &[complex]) && same(p, &[enzyme, substrate]))
        });
        // Nothing else may involve the complex.
        let own = |i: usize| i == b || i == c || Some(i) == unbinding;
        if m.reactions.iter().enumerate().any(|(i, r)| !own(i) && mentions(complex, r)) {
            continue;
        }
        if found.iter().any(|f| f.complex == complex || [f.binding, f.catalysis].contains(&b) || [f.binding, f.catalysis].contains(&c)) {
            continue;
        }
        found.push(Mechanism { binding: b, unbinding, catalysis: c, enzyme, substrate, complex, product });
    }
    found
}

/// The model as it is drawn: each mechanism replaced by one reaction S -> P,
/// named and styled as its catalysis step, with the enzyme as `-o` regulator.
pub fn apply(m: &Model) -> Model {
    let mechanisms = find(m);
    if mechanisms.is_empty() {
        return m.clone();
    }
    let mut out = m.clone();
    // Old reaction index -> new index (all steps of a mechanism map to one reaction).
    let mut map: HashMap<usize, usize> = HashMap::new();
    let mut reactions: Vec<Reaction> = Vec::new();
    let step_of = |i: usize| mechanisms.iter().find(|k| k.binding == i || k.catalysis == i || k.unbinding == Some(i));
    let mut new_index_of_mechanism: HashMap<usize, usize> = HashMap::new();
    for (i, r) in m.reactions.iter().enumerate() {
        match step_of(i) {
            None => {
                map.insert(i, reactions.len());
                reactions.push(r.clone());
            }
            Some(k) => {
                let key = k.catalysis;
                if let Some(&n) = new_index_of_mechanism.get(&key) {
                    map.insert(i, n);
                    continue;
                }
                let (bind, cat) = (&m.reactions[k.binding], &m.reactions[k.catalysis]);
                let part = |sp: usize| Part { sp, stoich: None, fixed: false };
                let collapsed = Reaction {
                    id: cat.id.clone(),
                    label: cat.label.clone(),
                    reversible: cat.reversible,
                    reactants: vec![part(k.substrate)],
                    products: vec![part(k.product)],
                    cof_in: bind.cof_in.iter().chain(&cat.cof_in).cloned().collect(),
                    cof_out: bind.cof_out.iter().chain(&cat.cof_out).cloned().collect(),
                    rate: None,
                };
                new_index_of_mechanism.insert(key, reactions.len());
                map.insert(i, reactions.len());
                reactions.push(collapsed);
            }
        }
    }
    out.reactions = reactions;
    for g in &mut out.regulations {
        g.rxn = map[&g.rxn];
    }
    for k in &mechanisms {
        let rxn = map[&k.catalysis];
        if !out.regulations.iter().any(|g| g.sp == k.enzyme && g.rxn == rxn) {
            out.regulations.push(Regulation { name: None, sp: k.enzyme, rxn, activates: true });
        }
        out.species[k.complex].main = false;
    }
    // The enzyme may now take part in no reaction of its own; it is drawn as a regulator.
    let in_reaction: Vec<bool> = (0..out.species.len())
        .map(|s| out.reactions.iter().any(|r| r.reactants.iter().chain(&r.products).any(|q| q.sp == s)))
        .collect();
    for (s, sp) in out.species.iter_mut().enumerate() {
        sp.main = in_reaction[s];
    }
    // Styles and placements that name a step now name the collapsed reaction.
    let by_reaction = std::mem::take(&mut out.styles.by_reaction);
    for (i, st) in by_reaction {
        let n = map[&i];
        let keep = step_of(i).is_none_or(|k| k.catalysis == i);
        if keep {
            out.styles.by_reaction.insert(n, st);
        }
    }
    for p in &mut out.places {
        if let How::Relative { target: Item::Reaction(i), .. } = &mut p.how {
            *i = map[i];
        }
    }
    out
}
