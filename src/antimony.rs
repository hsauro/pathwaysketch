//! Export to plain Antimony. Drawing statements have no counterpart and are dropped.

use crate::model::{Model, Part};

fn side(m: &Model, groups: [&[Part]; 2]) -> String {
    let terms: Vec<String> = groups
        .into_iter()
        .flatten()
        .map(|p| {
            let n = p.stoich.as_ref().map(|s| format!("{s} ")).unwrap_or_default();
            format!("{n}{}{}", if p.fixed { "$" } else { "" }, m.species[p.sp].id)
        })
        .collect();
    terms.join(" + ")
}

pub fn export(m: &Model) -> String {
    // Sections are separated by a blank line when they are not empty.
    let mut decl: Vec<String> = m.compartments.iter().map(|c| format!("compartment {c};")).collect();
    for s in &m.species {
        let place = s.compartment.map(|c| format!(" in {}", m.compartments[c])).unwrap_or_default();
        decl.push(format!("species {}{place};", s.id));
    }
    let mut reactions = Vec::new();
    for r in &m.reactions {
        let left = side(m, [&r.reactants, &r.cof_in]);
        let right = side(m, [&r.products, &r.cof_out]);
        let arrow = if r.reversible { "->" } else { "=>" };
        let eq = format!("{left} {arrow} {right}");
        let rate = r.rate.as_ref().map(|r| format!(" {r};")).unwrap_or_default();
        reactions.push(format!("{}: {};{rate}", r.id, eq.trim()));
    }
    let regulation = |g: &crate::model::Regulation| {
        let op = if g.activates { "-o" } else { "-|" };
        let name = g.name.as_ref().map(|n| format!("{n}: ")).unwrap_or_default();
        format!("{name}{} {op} {};", m.species[g.sp].id, m.reactions[g.rxn].id)
    };
    let sections: [Vec<String>; 5] = [
        decl,
        reactions,
        m.regulations.iter().map(regulation).collect(),
        m.assigns.iter().map(|(n, v)| format!("{n} = {v};")).collect(),
        m.labels.iter().map(|(n, t)| format!("{n} is \"{t}\";")).collect(),
    ];
    let body: Vec<String> = sections
        .iter()
        .filter(|s| !s.is_empty())
        .map(|s| s.iter().map(|l| format!("  {l}\n")).collect())
        .collect();
    let functions: String = m.functions.iter().map(|f| format!("{f}\n\n")).collect();
    format!("{functions}model {}\n{}end\n", m.name, body.join("\n"))
}
