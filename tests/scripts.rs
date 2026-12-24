use pathway_drawing_script::{to_antimony, to_svg};

const UPPER: &str = include_str!("../examples/upper_glycolysis.pds");
const TCA: &str = include_str!("../examples/glycolysis_tca.pds");

fn wrap(body: &str) -> String {
    format!("pathway T\n{body}\nend\n")
}

/// Error text for a script body; body line 1 is source line 2.
fn errors(body: &str) -> String {
    let errs = to_svg(&wrap(body)).expect_err("the script should be rejected");
    errs.iter().map(|e| e.to_string()).collect::<Vec<_>>().join("\n")
}

/// Position of the `nth` text element with this content.
fn text_at(svg: &str, text: &str, nth: usize) -> (f64, f64) {
    let line = svg.lines().filter(|l| l.contains(&format!(">{text}</text>"))).nth(nth).expect(text);
    let get = |key: &str| -> f64 {
        let rest = &line[line.find(key).unwrap() + key.len()..];
        rest[..rest.find('"').unwrap()].parse().unwrap()
    };
    (get(" x=\""), get(" y=\""))
}

fn svg(body: &str) -> String {
    let (svg, warnings) = to_svg(&wrap(body)).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    svg
}

#[test]
fn exports_the_documented_antimony() {
    let want = r#"model UpperGlycolysis
  compartment cytosol;
  species Glucose in cytosol;
  species G6P in cytosol;
  species ATP in cytosol;
  species ADP in cytosol;
  species F6P in cytosol;
  species F16BP in cytosol;
  species GAP in cytosol;
  species DHAP in cytosol;
  species F26BP in cytosol;

  HK: Glucose + ATP => G6P + ADP;
  PGI: G6P -> F6P; kf*G6P - kr*F6P;
  PFK: F6P + ATP => F16BP + ADP;
  ALD: F16BP -> GAP + DHAP;
  TPI: DHAP -> GAP;

  G6P -| HK;
  ATP -| PFK;
  F26BP -o PFK;

  kf = 2;
  kr = 1;

  F16BP is "Fructose 1,6-bisphosphate";
end
"#;
    assert_eq!(to_antimony(UPPER).unwrap(), want);
}

#[test]
fn export_keeps_stoichiometry_fixed_species_and_empty_sides() {
    let ant = to_antimony(&wrap("IN: => A\nR: $A + 2 B => 1.5e-3 C [X => ]\nOUT: C =>")).unwrap();
    assert!(ant.contains("  IN: => A;\n  R: $A + 2 B + X => 1.5e-3 C;\n  OUT: C =>;\n"), "{ant}");
}

#[test]
fn examples_draw_without_overlaps() {
    for src in [UPPER, TCA] {
        let (_, warnings) = to_svg(src).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
    }
}

#[test]
fn each_cofactor_use_gets_its_own_copy() {
    let (svg, _) = to_svg(UPPER).unwrap();
    // HK, PFK and the regulator of PFK.
    assert_eq!(svg.matches(">ATP</text>").count(), 3);
    assert_eq!(svg.matches(">G6P</text>").count(), 1);
}

#[test]
fn flow_follows_direction() {
    for (dir, dx, dy) in [("down", 0.0, 1.0), ("up", 0.0, -1.0), ("right", 1.0, 0.0), ("left", -1.0, 0.0)] {
        let s = svg(&format!("direction {dir}\nR: A => B"));
        let (a, b) = (text_at(&s, "A", 0), text_at(&s, "B", 0));
        let (x, y) = (b.0 - a.0, b.1 - a.1);
        assert!(x * dx + y * dy > 50.0 && (x * dy).abs() + (y * dx).abs() < 0.1, "{dir}: {x} {y}");
    }
}

#[test]
fn a_skip_reaction_does_not_bend_the_backbone() {
    let s = svg("R1: A => B\nR2: B => C\nR3: C => D\nR4: A => D");
    let x: Vec<f64> = ["A", "B", "C", "D"].iter().map(|t| text_at(&s, t, 0).0).collect();
    assert!(x.iter().all(|v| (v - x[0]).abs() < 0.1), "{x:?}");
}

#[test]
fn placement_and_alignment() {
    let s = svg("R: A => B\nM -o R\nplace B right of A by 120\nplace M at (40, 90)");
    let (a, b) = (text_at(&s, "A", 0), text_at(&s, "B", 0));
    assert!((b.0 - a.0 - 120.0).abs() < 0.02 && (b.1 - a.1).abs() < 0.02);
    assert_eq!(text_at(&s, "M", 0).0, 40.0);

    let s = svg("R1: A => B\nR2: A => C\nalign row: C, B");
    let (b, c) = (text_at(&s, "B", 0), text_at(&s, "C", 0));
    assert!(c.0 < b.0 && c.1 == b.1);

    let s = svg("R1: A => B + C\nalign column: A, C");
    assert!((text_at(&s, "A", 0).0 - text_at(&s, "C", 0).0).abs() < 0.02);
}

#[test]
fn cycles_go_the_way_they_are_told() {
    let body = "R1: A => B\nR2: B => C\nR3: C => D\nR4: D => A\ncycle K WAY: A, B, C, D";
    let s = svg(&body.replace("WAY", "clockwise"));
    assert!(text_at(&s, "B", 0).0 > text_at(&s, "D", 0).0);
    let s = svg(&body.replace("WAY", "counterclockwise"));
    assert!(text_at(&s, "B", 0).0 < text_at(&s, "D", 0).0);
}

#[test]
fn unusual_networks_still_draw() {
    for body in [
        "R: A => A",
        "R: A + B => 2 A",
        "R: A => B\nQ: B => A",
        "R: A => B\nQ: A => B",
        "R: A => \nQ: => A",
        "R1: A => B\nR2: B => C\nR3: C => A",
        "R1: A => B\nR2: C => D",
        "R: A + B + C => D + E [X + Y + Z => U + V + W]",
        "R: A => B\nA -| R\nB -o R",
        "R: A => B\nalign row: A, B",
        "R1: A => B\nR2: B => C\nR3: A => C\ncycle K: A, B, C",
    ] {
        let (svg, _) = to_svg(&wrap(body)).unwrap();
        assert!(!svg.contains("NaN") && !svg.contains("inf"), "{body}\n{svg}");
    }
}

#[test]
fn labels_are_escaped() {
    let s = svg("R: A => B\nA is \"a<b & c\"");
    assert!(s.contains(">a&lt;b &amp; c</text>"));
}

#[test]
fn errors_point_at_the_problem() {
    for (body, want) in [
        ("R: A => B [X -> Y]", "2:14: error: the arrow inside [...] must match"),
        ("R: A => B\nM -o Q", "3:6: error: 'Q' is not a reaction"),
        ("R: A => B\nR: B => C", "3:1: error: 'R' is defined twice"),
        ("R: A => B\nB: B => C", "already the name of a reaction"),
        ("R: A => gamma", "2:9: error: 'gamma' is a reserved word in Antimony"),
        ("R: A => B\nplace Z above A", "3:7: error: unknown species 'Z'"),
        ("R: A => B\nplace A above B\nplace A below B", "4:7: error: 'A' was already placed on line 3"),
        ("R: A => B\nplace A above B\nplace B below A", "depends on itself"),
        ("R: A => B\nplace A above B\nalign row: A, B", "by both 'place' and 'align'"),
        ("R: A => B [X =>]\nQ: B => C [X =>]\nplace X left of A", "'X' is drawn 2 times"),
        ("R: A => B [X =>]\nalign row: A, X", "only a cofactor or regulator"),
        ("R: A => B + C\nalign column: B, C", "cannot align 'C' in a column"),
        ("R: A => B\nstyle A { fill: bleu }", "3:17: error: 'fill' must be a color name"),
        ("R: A => B\nstyle A { colour: red }", "unknown property 'colour'"),
        ("R: A => B\nfoo bar", "3:1: error: 'foo' does not start a statement"),
        ("R: A B => C", "2:6: error: expected '->'"),
        ("R: [ATP => ADP]", "expected '->'"),
        ("R: => [ATP => ADP]", "needs a species outside"),
        ("", "the pathway has no reactions"),
    ] {
        let got = errors(body);
        assert!(got.contains(want), "script:\n{body}\nwanted: {want}\ngot: {got}");
    }
    // Every bad line is reported, not only the first.
    assert_eq!(errors("R: A =>> B\nQ: A\nS: A => B").lines().count(), 2);
    assert!(to_svg("pathway T\nR: A => B\n").unwrap_err()[0].msg.contains("missing 'end'"));
    assert!(to_svg("").is_err());
}

#[test]
fn feedforward_is_straight_unless_curved_is_asked_for() {
    let line = |style: &str| -> String {
        let s = svg(&format!("R1: A => B\nR2: B => C\nR3: C => D\nA -o R3\n{style}"));
        // The regulation line is the one just before its circle.
        let lines: Vec<&str> = s.lines().collect();
        let i = lines.iter().position(|l| l.contains("<circle")).unwrap();
        lines[i - 1].to_string()
    };
    for style in ["", "style regulations { route: straight }", "style reactions { route: curved }"] {
        let l = line(style);
        // Out, along and back in, with two rounded corners.
        assert_eq!((l.matches(" L").count(), l.matches(" C").count()), (3, 2), "{l}");
    }
    let l = line("style regulations { route: curved }");
    assert_eq!((l.matches(" L").count(), l.matches(" C").count()), (0, 1), "{l}");
    assert!(line("style regulations { stroke: teal }").contains("teal"));
    assert!(errors("R: A => B\nstyle regulations { route: wavy }").contains("'route' must be straight or curved"));
}

#[test]
fn skipping_reactions_are_curved_unless_straight_is_asked_for() {
    let body = "R1: A => B\nR2: B => C\nR3: C => D\nR4: A => D\nstyle R4 { stroke: teal }\n";
    let lines = |style: &str| -> Vec<String> {
        let s = svg(&format!("{body}{style}"));
        s.lines().filter(|l| l.contains("<path") && l.contains("teal")).map(String::from).collect()
    };
    let count = |v: &[String], what: &str| v.iter().map(|l| l.matches(what).count()).sum::<usize>();
    let v = lines("");
    assert_eq!((count(&v, " L"), count(&v, " C")), (0, 2), "{v:?}");
    for style in ["style R4 { route: straight }", "style reactions { route: straight }"] {
        // Each half has two lines and a rounded corner.
        let v = lines(style);
        assert_eq!((count(&v, " L"), count(&v, " C")), (4, 2), "{v:?}");
    }
    // Both ends of a reversible skip still get an arrowhead.
    let s = svg("R1: A => B\nR2: B => C\nR3: A -> C\nstyle R3 { route: straight; stroke: teal }");
    assert_eq!(s.lines().filter(|l| l.contains("<polygon") && l.contains("teal")).count(), 2);
}

#[test]
fn a_regulation_does_not_leave_along_a_straight_reaction() {
    // Skipping reactions arrive at both sides of D, so the regulation has to
    // share a side with one of them.
    let s = svg("R1: A => B\nR2: B => C\nR3: C => D\nS1: A => D\nS2: B => D\nD -| R1\n\
                 style reactions { route: straight }\nstyle regulations { stroke: teal }\n\
                 style S1 { stroke: red }\nstyle S2 { stroke: red }");
    let paths = |color: &str| -> Vec<Vec<f64>> {
        let lines = s.lines().filter(|l| l.contains("<path") && l.contains(color));
        let numbers = |l: &str| {
            let d = l.split('"').nth(1).unwrap().replace(['M', 'L', 'C'], "");
            d.split_whitespace().map(|v| v.parse().unwrap()).collect()
        };
        lines.map(numbers).collect()
    };
    let start = &paths("teal")[0];
    // The second half of each reaction ends at D, 4 + 6 or so from its box.
    let d = text_at(&s, "D", 0);
    let ends: Vec<(f64, f64)> = paths("red").iter().map(|v| (v[v.len() - 2], v[v.len() - 1])).collect();
    let ends: Vec<_> = ends.into_iter().filter(|e| (e.1 - d.1).abs() < 20.0).collect();
    assert_eq!(ends.len(), 2);
    assert!((ends[0].0 - d.0) * (ends[1].0 - d.0) < 0.0, "the reactions should use both sides");
    for e in ends {
        let same_side = (e.0 - d.0) * (start[0] - d.0) > 0.0;
        assert!(!same_side || (e.1 - start[1]).abs() > 5.0, "{s}");
    }
}
