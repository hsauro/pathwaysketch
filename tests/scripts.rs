use pathwaysketch::{to_antimony, to_svg};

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
    assert!(errors("R: A => B\nstyle regulations { route: wavy }").contains("'route' must be straight, curved or direct"));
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

#[test]
fn expressions_and_functions_pass_through_to_antimony() {
    let src = wrap("R: A => B; mm(A, Vm, Km)\nVm = 2*k\nk = 1e-3\nfunction mm(S, V, K)\n  V*S/(K + S)\nend");
    let ant = to_antimony(&src).unwrap();
    assert!(ant.starts_with("function mm(S, V, K)\n  V*S/(K + S)\nend\n\nmodel T\n"), "{ant}");
    assert!(ant.contains("  Vm = 2*k;\n  k = 1e-3;\n"), "{ant}");
    let errs = to_svg("pathway T\nR: A => B\nfunction f(x)\n  x\n").unwrap_err();
    assert!(errs[0].to_string().contains("3:1: error: missing 'end' for this function"), "{errs:?}");
    assert!(errors("R: A => B\nk =").contains("expected a value after '='"));
}

mod import {
    use pathwaysketch::{antimony_to_script, from_antimony::Options, to_antimony};

    fn script(ant: &str) -> String {
        antimony_to_script(ant, &Options::default()).unwrap()
    }

    #[test]
    fn cofactors_go_in_brackets_unless_a_side_would_be_empty() {
        let s = script("model m\n HK: Glc + ATP => G6P + ADP; k*Glc\n ATPase: ATP => ADP + Pi;\n PFK: F6P + atp_c => FBP + adp_c;\nend");
        assert!(s.contains("  HK: Glc => G6P [ATP => ADP]; k*Glc\n"), "{s}");
        // Every species is a cofactor here, so all stay in the main flow.
        assert!(s.contains("  ATPase: ATP => ADP + Pi\n"), "{s}");
        assert!(s.contains("  PFK: F6P => FBP [atp_c => adp_c]\n"), "{s}");
        let own = Options { cofactors: Some(vec!["Glc".into()]), ..Options::default() };
        let s = antimony_to_script("model m\n HK: Glc + ATP => G6P + ADP;\nend", &own).unwrap();
        assert!(s.contains("  HK: ATP => G6P + ADP [Glc =>]\n"), "{s}");
    }

    #[test]
    fn statements_are_carried_over_or_kept_as_comments() {
        let ant = r#"
function f(x)
  2*x
end
model other()
  K: X -> Y;
end
model *main()
  compartment cell = 2;
  species A in cell, $B in cell, C in cell, Lonely in cell;
  J0: A -> 2 C; f(k)*A   // a comment
  B => A; k*B; k = 0.5
  I -| J0;
  U -( J0;
  E1: at (time > 1): k = 2;
  X := k*2;
  A = 10;
  A is "Alpha";
  A.sboTerm = 247;
  A identity "http://example.org";
  unit volume = 1e-3 litre;
  main.notes = ```
    Notes over
    several lines: author=B.E.Shapiro
  ```
end
"#;
        let s = script(ant);
        for want in [
            "pathway main\n",
            "function f(x)",
            "  J0: A -> 2 C; f(k)*A\n",
            "  _J0: $B => A; k*B\n",
            "  I -| J0\n",
            "  compartment cell { A, B, C }\n",
            "  cell = 2\n  k = 0.5\n  A = 10\n",
            "  A is \"Alpha\"\n",
            "//   U -( J0",
            "//   Lonely",
            "//   E1: at (time > 1): k = 2",
            "//   X := k*2",
            "// 4 annotation statements",
        ] {
            assert!(s.contains(want), "missing {want:?} in\n{s}");
        }
        assert!(!s.contains("Shapiro") && !s.contains("K: X"), "{s}");
        // Antimony counts anonymous reactions and interactions together.
        let s = script("model m\n I -| X;\n A -> B;\n X: C -> D;\nend");
        assert!(s.contains("  _J1: A -> B\n"), "{s}");
        // And the script exports again.
        assert!(to_antimony(&script(ant)).unwrap().contains("J0: A -> 2 C; f(k)*A;"));
    }

    #[test]
    fn rate_law_species_become_regulators_with_their_sign() {
        let s = script(
            "model m\n species E, I, M;\n J1: A => B; k*A*E/(1 + (I/Ki)^n);\n J2: B => C; V*B*M/(K + M);\nend",
        );
        // E multiplies the rate (a kinase); I only divides it (an inhibitor); M does both.
        assert!(s.contains("  E -o J1    // from the rate law\n"), "{s}");
        assert!(s.contains("  I -| J1    // from the rate law\n"), "{s}");
        assert!(s.contains("//   M -o J2    (or -|)"), "{s}");
        // Regulators in no reaction are drawn as copies, so the script still draws.
        assert!(pathwaysketch::to_svg(&s).is_ok());
    }

    #[test]
    fn reactions_keep_their_ids_and_huge_models_are_not_drawn() {
        let s = script("model m\n J: A => B;\n J is \"a long reaction name\";\n A is \"Alpha\";\nend");
        assert!(s.contains("A is \"Alpha\"") && !s.contains("long reaction"), "{s}");
        let big: String = (0..501).map(|i| format!(" R{i}: S{i} => S{};\n", i + 1)).collect();
        let s = script(&format!("model m\n{big}end"));
        let err = pathwaysketch::to_svg(&s).unwrap_err();
        assert!(err[0].msg.contains("501 reactions"), "{err:?}");
        assert!(to_antimony(&s).is_ok());
    }

    #[test]
    fn models_without_reactions_are_refused() {
        assert!(antimony_to_script("model m\n x = 1;\nend", &Options::default()).is_err());
    }
}

#[test]
fn tikz_output() {
    let src = wrap("R_1: A_x => B [ATP => ADP]\nM -o R_1\nA_x is \"50% & #1\"\nstyle A_x { fill: firebrick; shape: ellipse }\nstyle B { fill: #DCEBFA; stroke: none }");
    let (pic, _) = pathwaysketch::to_tikz(&src, false).unwrap();
    assert!(pic.contains("\\begin{tikzpicture}[x=0.75pt, y=-0.75pt"), "{pic}");
    assert!(pic.ends_with("\\end{tikzpicture}\n") && !pic.contains("documentclass"));
    assert!(pic.contains("\\definecolor{pskfirebrick}{rgb}{.698,.132,.132}"), "{pic}");
    assert!(pic.contains("\\definecolor{pskdcebfa}{HTML}{DCEBFA}"), "{pic}");
    assert!(pic.contains("{50\\% \\& \\#1}") && pic.contains("{R\\_1}"), "{pic}");
    assert!(pic.contains("ellipse[x radius=") && pic.contains(".. controls ") && pic.contains("circle[radius="));
    // B has a fill but no outline.
    let b = pic.lines().find(|l| l.contains("fill=pskdcebfa")).unwrap();
    assert!(!b.contains("draw="), "{b}");
    let (doc, _) = pathwaysketch::to_tikz(&src, true).unwrap();
    assert!(doc.starts_with("\\documentclass[tikz, border=4pt]{standalone}") && doc.contains(&pic));
}

#[test]
fn pdf_needs_latex_and_says_so() {
    let (svg, _) = to_svg(UPPER).unwrap();
    assert!(!svg.is_empty());
    let tex = pathwaysketch::to_tikz(UPPER, true).unwrap().0;
    let err = pathwaysketch::pdf::compile(&tex, "no-such-latex-program").unwrap_err();
    assert!(err.contains("PDF output needs LaTeX, but 'no-such-latex-program' was not found"), "{err}");
    assert!(err.contains("write .svg instead") && err.contains("PATHWAYSKETCH_LATEX"), "{err}");
}

/// Only where LaTeX is installed.
#[test]
fn pdf_is_made_when_latex_is_installed() {
    let tex = pathwaysketch::to_tikz(UPPER, true).unwrap().0;
    match pathwaysketch::pdf::compile(&tex, pathwaysketch::pdf::DEFAULT_LATEX) {
        Ok(bytes) => assert!(bytes.starts_with(b"%PDF"), "not a PDF"),
        Err(e) if e.contains("was not found") => eprintln!("skipped: {e}"),
        Err(e) => panic!("{e}"),
    }
}

mod editor {
    use pathwaysketch::editor::{Editor, Request};

    fn req(ed: &Editor, method: &str, path: &str, query: &[(&str, &str)], body: &str) -> (u16, String) {
        let mut q: Vec<(String, String)> = query.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        q.push(("t".into(), ed.token.clone()));
        let r = Request {
            method: method.into(),
            path: path.into(),
            query: q,
            host: format!("127.0.0.1:{}", ed.port),
            body: body.as_bytes().to_vec(),
        };
        let res = ed.handle(&r);
        (res.status, String::from_utf8_lossy(&res.body).into_owned())
    }

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("pathwaysketch-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(name)
    }

    #[test]
    fn serves_renders_saves_and_exports() {
        let path = scratch("editor.pds");
        let _ = std::fs::remove_file(&path);
        let mut ed = Editor::new(path.clone(), "pathway P\n R: A => B\nend\n".into());
        ed.port = 4321;
        let (s, page) = req(&ed, "GET", "/", &[], "");
        assert_eq!(s, 200);
        assert!(page.contains(&ed.token) && !page.contains("__TOKEN__") && !page.contains("__FILE__"));
        // Before the first save the starting text is served.
        assert_eq!(req(&ed, "GET", "/source", &[], "").1, "pathway P\n R: A => B\nend\n");
        let (_, ok) = req(&ed, "POST", "/render", &[], "pathway P\n R: A => B\nend\n");
        assert!(ok.starts_with("{\"svg\":\"<svg") && ok.contains("\"errors\":[]"), "{ok}");
        let (_, bad) = req(&ed, "POST", "/render", &[], "pathway P\n R: A => B [X -> Y]\nend\n");
        assert!(bad.contains("\"svg\":null") && bad.contains("{\"line\":2,\"col\":15,"), "{bad}");
        assert_eq!(req(&ed, "POST", "/save", &[], "pathway Q\n R: A => B\nend\n").0, 200);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "pathway Q\n R: A => B\nend\n");
        assert_eq!(req(&ed, "GET", "/source", &[], "").1, "pathway Q\n R: A => B\nend\n");
        let (s, ant) = req(&ed, "POST", "/export", &[("fmt", "ant")], "pathway Q\n R: A => B\nend\n");
        assert!(s == 200 && ant.contains("R: A => B;"), "{ant}");
        let (s, tikz) = req(&ed, "POST", "/export", &[("fmt", "tikz")], "pathway Q\n R: A => B\nend\n");
        assert!(s == 200 && tikz.contains("tikzpicture"));
        let (s, msg) = req(&ed, "POST", "/export", &[("fmt", "svg")], "pathway Q\n R: A =>> B\nend\n");
        assert!(s == 422 && msg.starts_with("Fix the script first"), "{msg}");
        let (_, ex) = req(&ed, "GET", "/examples", &[], "");
        assert!(ex.contains("\"name\":\"Upper glycolysis\""));
        // Every example in the folder is offered.
        for f in std::fs::read_dir("examples").unwrap().map(|e| e.unwrap().path()) {
            if f.extension().is_some_and(|x| x == "pds") {
                let text = std::fs::read_to_string(&f).unwrap();
                let quoted = text.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n");
                assert!(ex.contains(&quoted), "{} is not in the Examples menu", f.display());
            }
        }
        let (s, script) = req(&ed, "POST", "/import", &[("name", "My model.ant")], "model m\n J: A + ATP => B + ADP;\nend\n");
        assert!(s == 200 && script.contains("J: A => B [ATP => ADP]"), "{script}");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn refuses_requests_without_the_key_or_from_elsewhere() {
        let mut ed = Editor::new(scratch("never.pds"), String::new());
        ed.port = 4321;
        let no_key = Request { method: "POST".into(), path: "/save".into(), query: vec![], host: "127.0.0.1:4321".into(), body: b"x".to_vec() };
        assert_eq!(ed.handle(&no_key).status, 403);
        let other_host = Request {
            method: "POST".into(),
            path: "/save".into(),
            query: vec![("t".into(), ed.token.clone())],
            host: "evil.example:4321".into(),
            body: b"x".to_vec(),
        };
        assert_eq!(ed.handle(&other_host).status, 403);
        assert!(!scratch("never.pds").exists());
    }
}

#[test]
fn compartments_enclose_their_reaction_labels() {
    use pathwaysketch::scene::{text_width, Shape};
    let src = std::fs::read_to_string("examples/glycolysis_model.pds").unwrap();
    for src in [src.as_str(), UPPER] {
        let scene = pathwaysketch::draw(src).unwrap().scene;
        let outline = scene
            .shapes
            .iter()
            .find_map(|s| match s {
                Shape::Box { rect, dashed: true, .. } => Some(*rect),
                _ => None,
            })
            .expect("a compartment outline");
        for s in &scene.shapes {
            if let Shape::Text { c, text, size, .. } = s {
                let hw = text_width(text, *size) / 2.0;
                let inside = c.x - hw >= outline.c.x - outline.hw && c.x + hw <= outline.c.x + outline.hw
                    && c.y - size / 2.0 >= outline.c.y - outline.hh && c.y + size / 2.0 <= outline.c.y + outline.hh;
                assert!(inside, "'{text}' sticks out of the compartment");
            }
        }
    }
}

#[test]
fn signaling_cycles_form_rows_and_cascades_go_down() {
    let src = std::fs::read_to_string("examples/mapk_cascade.pds").unwrap();
    let (cascade, warnings) = to_svg(&src).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let at = |t: &str| text_at(&cascade, t, 0);
    // Each level is a row, in order.
    for row in [&["MAPKKK", "MAPKKK-P"][..], &["MAPKK", "MAPKK-P", "MAPKK-PP"], &["MAPK", "MAPK-P", "MAPK-PP"]] {
        let y = at(row[0]).1;
        assert!(row.iter().all(|t| (at(t).1 - y).abs() < 0.1), "{row:?} is not a row");
        assert!(row.windows(2).all(|w| at(w[0]).0 < at(w[1]).0), "{row:?} is out of order");
    }
    // Each level sits below the one that activates it.
    assert!(at("MAPKKK").1 < at("MAPKK").1 && at("MAPKK").1 < at("MAPK").1);
    // Activation down the cascade is a direct line: one straight piece before each circle.
    let lines: Vec<&str> = cascade.lines().collect();
    for (i, _) in lines.iter().enumerate().filter(|(_, l)| l.contains("<circle")) {
        let d = lines[i - 1].split('"').nth(1).unwrap();
        assert!(d.matches(" L").count() == 1 && !d.contains(" C"), "not a direct line: {d}");
    }
    // Metabolic pathways are left alone: F6P/F16BP with PFK and FBPase stay in the flow.
    let s = svg("R0: G6P => F6P\nPFK: F6P => F16BP\nFBP: F16BP => F6P\nALD: F16BP => GAP");
    let xs: Vec<f64> = ["G6P", "F6P", "F16BP", "GAP"].iter().map(|t| text_at(&s, t, 0).0).collect();
    assert!(xs.iter().all(|x| (x - xs[0]).abs() < 0.1), "{xs:?}");
}

#[test]
fn a_phosphotransfer_joins_two_cycles() {
    let s = svg("Auto: EnvZ => EnvZp\nTrans: EnvZp + OmpR => EnvZ + OmpRp\nDephos: OmpRp => OmpR\nstyle Trans { stroke: teal }");
    let at = |t: &str| text_at(&s, t, 0);
    // Two rows, in the order the steps are written, the sensor above.
    assert!((at("EnvZ").1 - at("EnvZp").1).abs() < 0.1 && (at("OmpR").1 - at("OmpRp").1).abs() < 0.1);
    assert!(at("EnvZ").0 < at("EnvZp").0 && at("OmpR").0 < at("OmpRp").0, "{s}");
    assert!(at("EnvZ").1 < at("OmpR").1);
    // The transfer: two arcs (each two curve pieces) and one straight link.
    let teal: Vec<&str> = s.lines().filter(|l| l.contains("<path") && l.contains("teal")).collect();
    assert_eq!(teal.len(), 5, "{teal:?}");
    assert_eq!(teal.iter().filter(|l| l.contains(" L") && !l.contains(" C")).count(), 1);
}

#[test]
fn the_phosphatase_line_does_not_cross_the_phosphotransfer() {
    use pathwaysketch::scene::Shape;
    let src = std::fs::read_to_string("examples/two_component.pds").unwrap()
        .replace("end\n", "  style Trans { stroke: teal }\n  style regulations { stroke: purple }\nend\n");
    let scene = pathwaysketch::draw(&src).unwrap().scene;
    let polylines = |color: &str| -> Vec<Vec<pathwaysketch::geom::P>> {
        scene.shapes.iter().filter_map(|s| match s {
            Shape::Curve { curve, stroke, .. } if stroke == color => Some(curve.iter().flat_map(|c| c.samples()).collect()),
            _ => None,
        }).collect()
    };
    let cross = |a: (pathwaysketch::geom::P, pathwaysketch::geom::P), b: (pathwaysketch::geom::P, pathwaysketch::geom::P)| {
        let turn = |p: pathwaysketch::geom::P, q: pathwaysketch::geom::P, r: pathwaysketch::geom::P| (q - p).normal().dot(r - p);
        turn(a.0, a.1, b.0) * turn(a.0, a.1, b.1) < 0.0 && turn(b.0, b.1, a.0) * turn(b.0, b.1, a.1) < 0.0
    };
    let (transfer, regulation) = (polylines("teal"), polylines("purple"));
    assert!(!transfer.is_empty() && !regulation.is_empty());
    for t in &transfer {
        for r in &regulation {
            for a in t.windows(2) {
                for b in r.windows(2) {
                    assert!(!cross((a[0], a[1]), (b[0], b[1])), "a regulation line crosses the phosphotransfer");
                }
            }
        }
    }
}

#[test]
fn named_regulations_can_be_styled_and_exported() {
    let body = "R1: A => B\nR2: B => C\nR3: C => D\nfb: D -| R1\n";
    // Exported with its name.
    let ant = to_antimony(&wrap(body)).unwrap();
    assert!(ant.contains("  fb: D -| R1;\n"), "{ant}");
    // via: the line goes around the side asked for.
    let x_of = |style: &str| -> (f64, f64) {
        let s = svg(&format!("{body}style fb {{ stroke: teal; {style} }}"));
        let line = s.lines().find(|l| l.contains("<path") && l.contains("teal")).unwrap().to_string();
        let nums: Vec<f64> = line.split('"').nth(1).unwrap().replace(['M', 'L', 'C'], " ")
            .split_whitespace().map(|v| v.parse().unwrap()).collect();
        let xs: Vec<f64> = nums.iter().step_by(2).copied().collect();
        let a = text_at(&s, "A", 0).0;
        (xs.iter().cloned().fold(f64::MAX, f64::min) - a, xs.iter().cloned().fold(f64::MIN, f64::max) - a)
    };
    assert!(x_of("route: straight; via: left").0 < -20.0);
    assert!(x_of("route: straight; via: right").1 > 20.0);
    // direct: one straight piece.
    let s = svg(&format!("{body}style fb {{ stroke: teal; route: direct }}"));
    let line = s.lines().find(|l| l.contains("<path") && l.contains("teal")).unwrap();
    assert!(line.matches(" L").count() == 1 && !line.contains(" C"), "{line}");
    // Errors.
    assert!(errors(&format!("{body}style R1 {{ route: direct }}")).contains("'route: direct' applies to regulations"));
    assert!(errors(&format!("{body}style R1 {{ via: left }}")).contains("'via' applies to regulations"));
    assert!(errors(&format!("{body}style fb {{ via: up }}")).contains("'via' must be left, right, above or below"));
    assert!(errors("R1: A => B\nR1: A -| R1").contains("'R1' is defined twice"));
    // Imported named interactions keep their names.
    let script = pathwaysketch::antimony_to_script("model m\n J: A => B;\n i1: I -| J;\n species I;\nend\n", &Default::default()).unwrap();
    assert!(script.contains("  i1: I -| J\n"), "{script}");
}

#[test]
fn the_mitotic_trigger_draws_without_crossings() {
    use pathwaysketch::geom::P;
    use pathwaysketch::scene::Shape;
    let src = std::fs::read_to_string("examples/mitotic_trigger.pds").unwrap();
    let out = pathwaysketch::draw(&src).unwrap();
    assert!(out.warnings.is_empty(), "{:?}", out.warnings);
    let lines: Vec<Vec<P>> = out.scene.shapes.iter().filter_map(|s| match s {
        Shape::Curve { curve, width, .. } if *width < 2.0 => Some(curve.iter().flat_map(|c| c.samples()).collect()),
        _ => None,
    }).collect();
    let cross = |a: (P, P), b: (P, P)| {
        let turn = |p: P, q: P, r: P| (q - p).normal().dot(r - p);
        turn(a.0, a.1, b.0) * turn(a.0, a.1, b.1) < 0.0 && turn(b.0, b.1, a.0) * turn(b.0, b.1, a.1) < 0.0
    };
    let mut n = 0;
    for (i, a) in lines.iter().enumerate() {
        for b in &lines[..i] {
            for x in a.windows(2) {
                n += b.windows(2).filter(|y| cross((x[0], x[1]), (y[0], y[1]))).count();
            }
        }
    }
    assert_eq!(n, 0, "lines cross");
    // Wee1 above Cdc2 above Cdc25, as each enzyme sits on the side of the arc it acts on.
    let (svg, _) = to_svg(&src).unwrap();
    let y = |t: &str| text_at(&svg, t, 0).1;
    assert!(y("Wee1") < y("Cdc2 (active)") && y("Cdc2 (active)") < y("Cdc25"));
}

#[test]
fn spread_widens_cofactor_arcs_and_leaves_regulation_alone() {
    let body = "R1: A => B [X => Y]\nR2: B => C\nR3: C => D\nS1: E => F\nE -o R1\nD -| R1\nstyle regulations { stroke: teal }\n";
    let gap = |extra: &str| -> f64 {
        let s = svg(&format!("{body}{extra}"));
        (text_at(&s, "Y", 0).1 - text_at(&s, "X", 0).1).abs()
    };
    assert!(gap("style R1 { spread: 60 }") > gap("") + 40.0);
    // The regulation lines are drawn exactly as without spread.
    let lines = |extra: &str| -> Vec<String> {
        svg(&format!("{body}{extra}")).lines().filter(|l| l.contains("teal")).map(|l| l.to_string()).collect()
    };
    assert_eq!(lines(""), lines("style R1 { spread: 60 }"));
    assert!(errors(&format!("{body}style A {{ spread: 40 }}")).contains("'spread' applies to reactions"));
    assert!(errors(&format!("{body}style R1 {{ spread: -3 }}")).contains("'spread' must be a distance"));
}

mod collapse {
    use pathwaysketch::{antimony_to_script, compile, to_antimony, to_svg};

    const MECHANISMS: &str = "pathway M
  b1: S + E -> ES
  c1: ES => E + P
  b2: P + F -> FP
  u2: FP => F + P
  c2: FP => F + S
  X -| c1
end
";

    #[test]
    fn mechanisms_are_found_with_or_without_an_unbinding_step() {
        let m = compile(MECHANISMS).unwrap();
        let found = pathwaysketch::collapse::find(&m);
        assert_eq!(found.len(), 2, "{found:?}");
        let id = |i: usize| m.species[i].id.as_str();
        assert_eq!((id(found[0].enzyme), id(found[0].substrate), id(found[0].product)), ("E", "S", "P"));
        assert!(found[1].unbinding.is_some() && id(found[1].complex) == "FP");
    }

    #[test]
    fn collapsing_changes_the_drawing_only() {
        let collapsed = MECHANISMS.replace("pathway M\n", "pathway M\n  collapse complexes\n");
        // The model is the same.
        assert_eq!(to_antimony(MECHANISMS).unwrap(), to_antimony(&collapsed).unwrap());
        // The drawing has no complexes, a cycle S <-> P, and both enzymes.
        let (svg, _) = to_svg(&collapsed).unwrap();
        assert!(!svg.contains(">ES</text>") && !svg.contains(">FP</text>"), "{svg}");
        for t in ["S", "P", "E", "F", "X"] {
            assert!(svg.contains(&format!(">{t}</text>")), "{t} missing");
        }
        let (plain, _) = to_svg(MECHANISMS).unwrap();
        assert!(plain.contains(">ES</text>"));
    }

    #[test]
    fn a_complex_used_elsewhere_is_left_alone() {
        let s = MECHANISMS.replace("end\n", "  ES -o b2\nend\n");
        let m = compile(&s).unwrap();
        assert!(pathwaysketch::collapse::find(&m).iter().all(|k| m.species[k.complex].id != "ES"));
    }

    #[test]
    fn the_importer_asks_for_collapsing_when_it_finds_mechanisms() {
        let ant = "model m\n b1: S + E -> ES; k1*S*E - k2*ES;\n c1: ES => E + P; k3*ES;\nend\n";
        let script = antimony_to_script(ant, &Default::default()).unwrap();
        assert!(script.contains("  collapse complexes\n"), "{script}");
        let plain = antimony_to_script("model m\n J: A => B; k*A;\nend\n", &Default::default()).unwrap();
        assert!(!plain.contains("collapse"));
    }
}
