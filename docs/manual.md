# PathwaySketch manual

PathwaySketch draws biochemical pathways from a short text script. One script gives
a figure (SVG, PDF or TikZ for LaTeX) and a plain Antimony model.

**How it relates to Antimony.** A PathwaySketch script is Antimony's reaction
notation plus drawing commands. Antimony cannot read a script directly, but
PathwaySketch converts both ways: it exports a script to a valid Antimony model, and
it reads Antimony models. Only what the other side cannot hold is left out: drawing
commands when going to Antimony; rules, events and annotations (kept as comments)
when coming from it. [Section 2](#pathwaysketch-and-antimony) has the details.

![How PathwaySketch relates to Antimony](img/overview.svg)

<details>
<summary>This diagram was drawn by PathwaySketch from this script</summary>

<!-- figure: overview -->
```
pathway Overview
  direction right
  CONVERT: Ant -> Script
  DRAW:    Script => Fig
  Ant is "Antimony model (.ant)"
  Script is "PathwaySketch script (.pds)"
  Fig is "Figure: SVG, PDF, TikZ"
  CONVERT is "import / export"
  DRAW is "draw"
  style species { fill: #F4F6F8 }
  style Script { fill: #DCEBFA; width: 1.6 }
  style reactions { font: 12 }
end
```

</details>

This manual explains the language with small examples. Every example script below
is checked by the test suite, and every figure was drawn by PathwaySketch from the
script shown with it.

**Contents**

1. [A first script](#1-a-first-script)
2. [How a script is written](#2-how-a-script-is-written), including
   [PathwaySketch and Antimony](#pathwaysketch-and-antimony)
3. [Reactions](#3-reactions)
4. [Cofactors](#4-cofactors)
5. [Regulation](#5-regulation), including
   [styling one regulation line](#styling-one-regulation-line) (named regulations, `route`, `via`)
6. [Rate laws, values and labels](#6-rate-laws-values-and-labels)
7. [Compartments](#7-compartments)
8. [Layout](#8-layout), including
   [signaling: modification cycles and cascades](#signaling-modification-cycles-and-cascades)
9. [Styles](#9-styles)
10. [Antimony](#10-antimony)
11. [Output formats](#11-output-formats)
12. [The editor](#12-the-editor)
13. [Error messages](#13-error-messages)
14. [Quick reference](#14-quick-reference)

---

## 1. A first script

<!-- figure: first -->
```
pathway First
  R1: Glucose => G6P
  R2: G6P -> F6P
end
```

![A first pathway](img/first.svg)

Each line inside `pathway ... end` is one statement. `R1: Glucose => G6P` is a
reaction named `R1` that turns glucose into glucose 6-phosphate. You never give
coordinates: PathwaySketch works out where everything goes.

To draw it, save the script as `first.pds` and run

```
pathwaysketch first.pds                 (writes first.svg)
pathwaysketch edit first.pds            (opens the editor in your browser)
```

## 2. How a script is written

- A script starts with `pathway Name` and ends with `end`.
- One statement per line. A trailing `;` is allowed but not needed.
- `//` starts a comment, which runs to the end of the line.
- Names contain letters, digits and `_`, and do not start with a digit. They are
  case-sensitive: `ATP` and `atp` are different species.
- Statements can come in any order. A species exists as soon as it is used.
- Species, reactions and compartments share one set of names, so a reaction and a
  species cannot have the same name.
- A few words are reserved because Antimony uses them, for example `in`, `at`,
  `is`, `end`, `time`, `gamma` and `species`. You will get an error naming the word
  if you use one.

### PathwaySketch and Antimony

If you know Antimony, most of a script will look familiar. Reactions, rate laws,
regulation, values, labels and functions are written the same way. PathwaySketch
adds a few things that Antimony has no syntax for, because they are about the
drawing:

| In a script | Also Antimony? | Meaning |
|---|---|---|
| `R1: A + B => C` | yes | a reaction |
| `R1: A => B ; k*A` | yes | a reaction with its rate law |
| `I -\| R1`, `X -o R1` | yes | inhibition, activation |
| `k = 0.5`, `A is "Alpha"` | yes | a value, a label |
| `function f(x) ... end` | yes | a function |
| `pathway Name ... end` | no: Antimony writes `model Name() ... end` | the whole script |
| `R1: A => B [ATP => ADP]` | **no: PathwaySketch only** | cofactors, see [section 4](#4-cofactors) |
| `compartment c { A, B }` | no: Antimony writes `species A in c` | a compartment and its species |
| `direction`, `align`, `place`, `cycle`, `style` | no | layout and appearance |

Antimony also wants a `;` at the end of each reaction; a script does not.

So a script is not an Antimony file, and Antimony tools cannot read it directly.
Export it instead, which translates everything that belongs to the model and drops
the drawing statements:

```
pathwaysketch glycolysis.pds -o glycolysis.ant
```

The other way round, an Antimony model can be imported into a script (see
[section 10](#10-antimony)).

## 3. Reactions

A reaction is written `Name: reactants arrow products`.

<!-- figure: reactions -->
```
pathway Kinds
  IN:  => A                // a source: nothing on the left
  R1:  A => B              // irreversible
  R2:  B -> C              // reversible
  R3:  C + D => 2 E        // two reactants, stoichiometry 2
  OUT: E =>                // a sink: nothing on the right
end
```

![Kinds of reactions](img/reactions.svg)

- `=>` is irreversible and drawn with one arrowhead. `->` is reversible and drawn
  with arrowheads at both ends. This follows Antimony, where `->` means reversible.
- Join several species with `+`. A number in front of a species is its
  stoichiometry; numbers other than 1 are shown next to the line.
- A side may be empty: `=> A` is a source and `E =>` a sink. They are drawn with a
  free end.
- `$` in front of a species marks it as fixed (a boundary species), as in
  Antimony: `R0: $Glucose => G6P`. This only affects the exported model.

## 4. Cofactors

**The square brackets are PathwaySketch syntax, not Antimony.** They add no
chemistry. They only say which species to draw beside a reaction, as a small arc,
instead of in the main line of the pathway.

`HK: Glucose => G6P [ATP => ADP]` reads: HK turns glucose into G6P, and at the same
time ATP into ADP. Written as one reaction, that is `Glucose + ATP => G6P + ADP`,
which is exactly what the Antimony export contains. The species on the left of the
arrow inside the brackets join the reactants; those on the right join the products:

| In a script | Exported to Antimony |
|---|---|
| `HK: Glucose => G6P [ATP => ADP]` | `HK: Glucose + ATP => G6P + ADP;` |
| `PDH: Pyruvate => AcCoA [NAD + CoA => NADH + CO2]` | `PDH: Pyruvate + NAD + CoA => AcCoA + NADH + CO2;` |
| `ENO: PG2 -> PEP [-> H2O]` | `ENO: PG2 -> PEP + H2O;` |

Why bother? ATP, NAD and the like take part in many reactions. Drawn in the main
line, they would pull the pathway apart and fill the figure with long lines.
Writing `HK: Glucose + ATP => G6P + ADP` without brackets is also correct; ATP and
ADP are then drawn as ordinary species in the pathway.

<!-- figure: cofactors -->
```
pathway Cofactors
  HK:  Glucose => G6P [ATP => ADP]
  PGI: G6P -> F6P
  PFK: F6P => F16BP [ATP => ADP]
  PDH: Pyruvate => AcCoA [NAD + CoA => NADH + CO2]
end
```

![Cofactors](img/cofactors.svg)

- Inside the brackets, inputs go on the left of the arrow and outputs on the right.
  The arrow must match the reaction's arrow (`=>` with `=>`, `->` with `->`).
- Either side may be empty: `[=> CO2]` releases CO2 without a cofactor input.
- Each use of a cofactor is drawn as its own copy, so ATP can appear at many
  reactions without long lines across the figure. In the model all copies are the
  same species.
- The cofactor arc always shows the written direction, even for a reversible
  reaction. `style ... { arrow: double }` puts arrowheads on both ends (see
  [Styles](#9-styles)).
- Which species count as cofactors is your choice: anything can go in brackets.
  When an Antimony model is imported, common cofactors are put in brackets for you.

## 5. Regulation

`-|` is inhibition and `-o` is activation. The species comes first, then the
reaction it acts on.

<!-- figure: regulation -->
```
pathway Regulation
  R1: A => B
  R2: B => C
  R3: C => D
  I -| R1         // an inhibitor that is not in any reaction
  X -o R3         // an activator
  D -| R1         // feedback from a species in the pathway
end
```

![Regulation](img/regulation.svg)

- A regulator that takes part in no reaction (here `I` and `X`) gets its own small
  copy next to the reaction, with a short line.
- A regulator that is already in the pathway (here `D`) is connected by a line from
  its place in the pathway: feedback or feedforward. By default that line is made
  of horizontal and vertical pieces that go around the pathway.
- `style regulations { route: curved }` draws those lines as single arcs instead
  (see [Styling one regulation line](#styling-one-regulation-line) to change just one):

<!-- figure: regulation-curved -->
```
pathway RegulationCurved
  R1: A => B
  R2: B => C
  R3: C => D
  D -| R1
  style regulations { route: curved }
end
```

![Curved feedback](img/regulation-curved.svg)

### Styling one regulation line

A regulation can be given a name, as in Antimony: `w1: Wee1 -o Inh`. A named
regulation can be styled on its own, which is useful when lines cross.

Here the feedback line goes around the left side, where there is room:

<!-- figure: hints-default -->
```
pathway Hints
  R1: A => B
  R2: B => C
  R3: C => D
  fb: D -| R1
  style fb { stroke: firebrick }
end
```

![The feedback line on its default side](img/hints-default.svg)

Naming it `fb` lets one style move it to the other side:

<!-- figure: hints -->
```
pathway Hints
  R1: A => B
  R2: B => C
  R3: C => D
  fb: D -| R1
  style fb { route: straight; via: right; stroke: firebrick }
end
```

![The same line taken around the right side with via](img/hints.svg)

- `route: direct` draws one straight line; `straight` uses horizontal and vertical
  pieces; `curved` one arc.
- `via: left`, `right`, `above` or `below` takes a routed line around that side of
  the figure. If no route can go that way you get a warning, and the line is drawn
  the usual way.
- Colors and widths work as for any style. Names follow the same rules as species
  and reactions, and they are kept when exporting to Antimony.

Try the automatic layout first: it often needs no hints at all (see the mitotic
trigger example below).

## 6. Rate laws, values and labels

None of these change the layout. They make the script a complete kinetic model,
which is exported to Antimony.

```
pathway Kinetics
  HK:  Glucose => G6P [ATP => ADP] ; Vm*Glucose/(Km + Glucose)
  PGI: G6P -> F6P ; kf*G6P - kr*F6P

  Vm = 10
  Km = 0.1
  kf = 2*kr             // a value may be an expression
  kr = 1
  Glucose = 5           // a species value is its initial amount

  G6P is "Glucose 6-phosphate"
end
```

- **Rate law:** everything after `;` on a reaction line. It is passed to Antimony
  unchanged; PathwaySketch does not check it.
- **Values:** `name = value`, where the value is a number or an expression, one per line.
- **Labels:** `name is "text"` sets the text shown for a species, reaction or
  compartment. Use it for long names or names with spaces and punctuation. The
  label replaces the name in the figure.
- **Functions:** Antimony function definitions can be included as a block. They are
  passed to the export unchanged:

```
pathway WithFunction
  R1: S => P ; mm(S, Vm, Km)
  function mm(S, V, K)
    V*S/(K + S)
  end
end
```

## 7. Compartments

`compartment name { species, ... }` puts species in a compartment. A compartment is
outlined with a dashed box around its species and their reactions.

<!-- figure: compartments -->
```
pathway Transport
  direction right
  UPT: Glc_out -> Glc_in
  HK:  Glc_in => G6P [ATP => ADP]
  PGI: G6P -> F6P

  Glc_out is "Glucose"
  Glc_in is "Glucose"
  compartment outside { Glc_out }
  compartment cell { Glc_in, G6P, F6P, ATP, ADP }
  cell is "Cytosol"
end
```

![Compartments](img/compartments.svg)

- A species belongs to one compartment. To draw transport, use two species (here
  `Glc_out` and `Glc_in`) and give both the same label.
- A compartment's label is shown in its top left corner.
- If a species from elsewhere ends up inside a compartment's box, the outline is
  left out and you get a warning. Rearranging with `align` or `place` usually fixes
  it.

## 8. Layout

PathwaySketch places species in levels along the direction of flow: each species
goes below (or after) the species it is made from. Within a level, species are
spread out so that lines are as straight as possible. Cofactors, regulators and
labels then take the least crowded spot near their reaction.

The statements in this section adjust that layout. They are not exported to
Antimony.

### direction

`direction down` (the default), `up`, `left` or `right` sets which way the pathway
flows. The compartment example above uses `direction right`.

### align

`align row: A, B, ...` puts species on one horizontal line, and `align column: A, B, ...`
on one vertical line, whatever the direction of flow. Species side by side on one
level appear in the order listed.

Without `align`, the triose phosphates of aldolase end up one under the other,
because GAP is made from DHAP:

<!-- figure: branch -->
```
pathway Branch
  ALD:   F16BP -> DHAP + GAP
  TPI:   DHAP -> GAP
  GAPDH: GAP -> BPG [NAD + Pi -> NADH]
end
```

![A branch without align](img/branch.svg)

With `align row: DHAP, GAP` they sit side by side, as in a textbook:

<!-- figure: branch-aligned -->
```
pathway BranchAligned
  ALD:   F16BP -> DHAP + GAP
  TPI:   DHAP -> GAP
  GAPDH: GAP -> BPG [NAD + Pi -> NADH]
  align row: DHAP, GAP
end
```

![A branch with align row](img/branch-aligned.svg)

### place

`place` moves one species. It can be placed next to another species or next to a
reaction, or at fixed coordinates:

```
place F26BP left of PFK          // next to a reaction
place M below G6P by 80          // 80 between centers
place X at (40, 120)             // pixels, y pointing down
```

The relations are `left of`, `right of`, `above` and `below`. Without `by`, the two
boxes are 45 apart. With `at`, (0, 0) is the top left corner of the automatic layout.

A regulator copy normally goes on the side away from the cofactors. Here `place`
puts it on the other side:

<!-- figure: place -->
```
pathway Place
  R1: A => B [ATP => ADP]
  R2: B => C
  M -| R2
  place M right of R2
end
```

![Placing a regulator](img/place.svg)

Rules for `place`:

- A species in the main pathway can be placed only next to another such species, or
  at coordinates. The rest of the layout does not move to make room.
- A cofactor or regulator copy can be placed next to anything, as long as that
  species is drawn only once. A species drawn several times (ATP at three
  reactions) cannot be placed, because it is not clear which copy to move.
- A species can be positioned by only one statement: `place`, `align` or `cycle`.

### cycle

`cycle Name: A, B, C, ...` draws the listed species on a circle, the first one at the
top, going `clockwise` (the default) or `counterclockwise`. The reactions between
them must still be written; `cycle` only arranges.

<!-- figure: cycle -->
```
pathway Cycle
  R1: S + A => B
  R2: B -> C
  R3: C => D [NAD => NADH]
  R4: D -> A
  cycle K clockwise: A, B, C, D
end
```

![A cycle](img/cycle.svg)

A species that joins the cycle from outside (here `S`) comes in from above. The
cofactors of cycle reactions go on the outside of the circle.

### Signaling: modification cycles and cascades

Protein signaling networks are drawn the way textbooks draw them, without any
layout statements:

- Two reactions that undo each other, such as a phosphorylation `X => Xp` and its
  dephosphorylation `Xp => X`, are drawn as two arcs, one on each side, with each
  enzyme coming in from the outside.
- A chain of forms that only turn into each other, such as X, Xp and Xpp, becomes a
  row, in the order the reactions are written.
- When a species activates (`-o`) a reaction in a separate part of the network, as
  an active kinase does, it is placed on the side that reaction's arc bulges
  towards, so that its line can come straight in. In a cascade that means the
  activated level goes below. A row may be drawn in reverse order if that lets
  every enzyme sit on the right side, as in the mitotic trigger example, where
  Wee1, Cdc2 and Cdc25 end up stacked with no lines crossing. Inhibition (`-|`)
  does not move anything, because it is usually feedback.

<!-- figure: mapk -->
```
pathway MAPK
  P1: MKKK => MKKKp
  D1: MKKKp => MKKK
  P2: MKK => MKKp
  P3: MKKp => MKKpp
  D2: MKKpp => MKKp
  D3: MKKp => MKK
  P4: MK => MKp
  P5: MKp => MKpp
  D4: MKpp => MKp
  D5: MKp => MK

  Ras -o P1
  MKKKp -o P2
  MKKKp -o P3
  MKKpp -o P4
  MKKpp -o P5
  MKpp -| P1          // feedback
  style species { fill: #DCEBFA }
end
```

![A MAPK cascade](img/mapk.svg)

A reaction that moves two species at once, such as the phosphate transfer of a
bacterial two-component system (`EnvZp + OmpR => EnvZ + OmpRp`), counts as a step
of both cycles. It is drawn as two facing arcs, one in each cycle, joined by a link:

<!-- figure: two-component -->
```
pathway TwoComponent
  Auto:   EnvZ => EnvZp [ATP => ADP]
  Trans:  EnvZp + OmpR => EnvZ + OmpRp
  Dephos: OmpRp => OmpR [=> Pi]
  Osm -o Auto
  EnvZ -o Dephos
  style species { fill: #DCEBFA }
end
```

![A two-component system](img/two-component.svg)

More signaling examples are in the `examples` folder and in the editor's Examples
menu: Ras to ERK, an ultrasensitive switch, the mitotic trigger, and cAMP with PKA.

#### Enzyme mechanisms written step by step

Many kinetic models, especially mass-action models from BioModels, write each
enzyme step through its complex: binding `S + E -> ES`, catalysis `ES => E + P`,
and sometimes a separate unbinding step `ES => E + S`. The drawing statement
`collapse complexes` draws each such mechanism the way textbooks do: one reaction
`S => P`, catalysed by E, without the complex.

<!-- figure: collapse -->
```
pathway Mechanisms
  collapse complexes
  bind1: X + Kin -> XKin
  cat1:  XKin => Kin + Xp
  bind2: Xp + Pase -> XpPase
  cat2:  XpPase => Pase + X
  style species { fill: #DCEBFA }
end
```

![Enzyme mechanisms drawn as catalysed reactions](img/collapse.svg)

- Only the drawing changes: the model and its Antimony export keep every step and
  rate law. The collapsed reaction is named and styled as the catalysis step.
- A complex is only collapsed if it takes part in nothing but its own steps, and is
  not positioned or styled. Otherwise its mechanism is drawn as written.
- When an Antimony model contains such mechanisms, the import adds
  `collapse complexes` for you; delete the line to draw every step.
- Models built from genuine multi-protein complexes, such as scaffold assembly
  models, stay dense: those complexes are real species, so they are kept.

A pair of opposite reactions inside a metabolic pathway, such as PFK and FBPase
between F6P and F16BP, is also drawn as two arcs, but stays in the flow of the
pathway.

### Reactions that skip steps

A reaction that jumps over several species, such as a bypass, bends around the
pathway in one arc. `route: straight` draws it in horizontal and vertical pieces
instead:

<!-- figure: skip -->
```
pathway Skip
  R1: A => B
  R2: B => C
  R3: C => D
  R4: A => D
end
```

![A skipping reaction, curved](img/skip.svg)

<!-- figure: skip-straight -->
```
pathway SkipStraight
  R1: A => B
  R2: B => C
  R3: C => D
  R4: A => D
  style R4 { route: straight }
end
```

![A skipping reaction, straight](img/skip-straight.svg)

`style reactions { route: straight }` does this for every reaction. It only changes
reactions that have to go around something.

## 9. Styles

`style target { property: value; ... }` changes how things look. The target is a
species, reaction or named regulation, or one of the groups `species`,
`cofactors`, `reactions` and `regulations`.

<!-- figure: styles -->
```
pathway Styles
  R1: A => B [ATP => ADP]
  R2: B => C
  R3: C => D
  style species { fill: #DCEBFA }
  style D { shape: ellipse; fill: honeydew }
  style R2 { stroke: firebrick; width: 2.5 }
  style cofactors { font: 9 }
end
```

![Styles](img/styles.svg)

| Property | Values | Used for |
|---|---|---|
| `fill` | a color name, `#RRGGBB`, or `none` | species, cofactors |
| `stroke` | the same | species outlines, reaction and regulation lines |
| `width` | a number (line width) | outlines and lines |
| `font` | a number (font size) | text |
| `shape` | `rounded`, `rect`, `ellipse`, `none` | species, cofactors |
| `arrow` | `single`, `double` | reactions |
| `route` | `straight`, `curved`; for regulations also `direct` | reactions, regulations |
| `via` | `left`, `right`, `above`, `below` | regulations |
| `spread` | how wide the cofactor arcs are, in pixels (default 24) | reactions |

- Colors are the usual web color names (`firebrick`, `honeydew`, `steelblue`, ...)
  or hex codes like `#DCEBFA`.
- A style for one name wins over a style for its group, so `style D` above
  overrides `style species` for D.
- A reaction's color and width also apply to the regulation lines that end at it.
- `spread` widens a reaction's cofactor arcs: the cofactors move further out, and
  the arcs join the reaction on either side of its middle instead of at it. That
  leaves the middle free for regulation lines, which are drawn as before. The Ras
  to ERK example uses `style GEF { spread: 60 }` for its GTP/GDP exchange, which is
  activated by the receptor and inhibited by ERK feedback.
- Defaults: species are white rounded boxes with dark outlines; cofactors are plain
  text in a smaller font; lines are dark gray.

## 10. Antimony

### Export

`pathwaysketch model.pds -o model.ant` writes a plain Antimony model. Cofactors join
their reactions, regulation becomes Antimony interactions, and rate laws, values,
functions, compartments and labels are kept. Layout and styles are left out because
Antimony has no place for them.

### Import

An Antimony model can be drawn directly, or turned into a script to edit:

```
pathwaysketch model.ant                     (figure)
pathwaysketch model.ant -o model.pds        (script to edit)
pathwaysketch edit model.ant                (imports into model.pds and opens the editor)
```

- Common cofactors (ATP, ADP, NAD, NADH, NADP, NADPH, CoA, Pi, H2O, CO2 and others)
  are put in brackets, so `HK: Glucose + ATP => G6P + ADP` becomes
  `HK: Glucose => G6P [ATP => ADP]`. Names are matched without case, ignoring compartment
  suffixes such as `_c`. If all the species on one side of a reaction are
  cofactors, they stay in the main flow. `--cofactors A,B,C` replaces the list, and
  `--cofactors none` turns it off.
- A species that appears in a rate law but is not a reactant or product regulates
  that reaction, as a kinase does. It is drawn as an activator (`-o`) if it
  multiplies the rate, and as an inhibitor (`-|`) if it only appears in a
  denominator, as in `1 + (I/Ki)^n`. These lines are marked `// from the rate law`.
  When the rate law does not make it clear, the line is left as a comment.
- Anything else that cannot be drawn is listed as comments at the end of the
  script: rules, events and species in no reaction.
- Annotations (units, SBO terms, links, notes) and reaction display names are
  left out. `--ids` also uses species ids instead of display names.
- Exporting an imported script gives back the same reactions, rate laws and
  stoichiometry as the original.

## 11. Output formats

The extension of the output file picks the format:

| Output | What it is |
|---|---|
| `-o fig.svg` | SVG figure (the default). Opens in any browser; edit it in Inkscape. |
| `-o fig.pdf` | PDF. **Needs LaTeX** (TeX Live or MiKTeX): it runs `pdflatex`. |
| `-o fig.tikz` | A TikZ picture to paste or `\input` into a LaTeX document that loads `tikz`. |
| `-o fig.tex` | A complete LaTeX document that compiles on its own with `pdflatex`. |
| `-o model.ant` | An Antimony model. |
| `-o model.pds` | A script, from Antimony input. |

Without LaTeX, PDF output stops with a message that says so; use SVG, or write
`.tex` and compile it elsewhere. If `pdflatex` is installed but not found, set the
environment variable `PATHWAYSKETCH_LATEX` to its full path.

In a LaTeX document, a TikZ picture can be scaled like any figure:

```
\begin{figure}
  \centering
  \resizebox{0.6\linewidth}{!}{\input{fig.tikz}}
  \caption{Glycolysis.}
\end{figure}
```

## 12. The editor

`pathwaysketch edit file.pds` opens an editor in your browser, with the script on
the left and the figure on the right. The figure is redrawn as you type.

- Errors are listed under the script and marked in the margin; click one to go to
  its line. The last good figure stays visible, greyed out, until the error is fixed.
- **Save** (or Ctrl+S) writes the file. A file that does not exist yet is created
  on the first save.
- **Export** downloads SVG, PDF, TikZ picture or TikZ document, and **Save Antimony**
  downloads the model as an Antimony file.
  **Copy TikZ** copies the TikZ picture to the clipboard.
- **Open Sketch** loads a script (`.pds`) into the editor, and **Import Antimony** turns
  an Antimony file into a script. Save still writes the file the editor was
  started with, which is shown at the top.
- **Examples** loads one of the example scripts, and **Help** shows a short
  reference.
- The editor runs only on your computer. Stop it with Ctrl+C in the terminal
  where you started it; closing the browser tab does not stop it.

The editor is also a desktop application, `pathwaysketch-desktop`, with its own
window and the same features (see the README for building it). Open a file by
giving it on the command line or with Open Sketch.

The same editor also works as a web page, with nothing to install. There, Save
downloads the script, the browser keeps your script between visits, and PDF is not
offered because a browser cannot run LaTeX (use SVG or the TikZ document).

## 13. Error messages

Errors give the line and column, and every bad line is reported, not just the first.
A few common ones:

<!-- error: the arrow inside [...] must match the reaction's arrow -->
```
pathway Mismatch
  HK: Glucose => G6P [ATP -> ADP]
end
```

`2:27: error: the arrow inside [...] must match the reaction's arrow`. HK is
irreversible (`=>`), so its cofactors must use `=>` too.

<!-- error: 'PFX' is not a reaction -->
```
pathway Typo
  PFK: F6P => F16BP
  ATP -| PFX
end
```

`3:10: error: 'PFX' is not a reaction`. A regulation must name a reaction.

<!-- error: 'gamma' is a reserved word in Antimony -->
```
pathway Reserved
  R1: A => gamma
end
```

`2:12: error: 'gamma' is a reserved word in Antimony; choose another name`.

<!-- error: 'ATP' is drawn 2 times -->
```
pathway Ambiguous
  HK:  Glucose => G6P [ATP => ADP]
  PFK: F6P => F16BP [ATP => ADP]
  place ATP left of HK
end
```

`4:9: error: 'ATP' is drawn 2 times, so 'place' cannot tell which one to move`.

Warnings do not stop the figure. They say when two things overlap, or when a
compartment could not be outlined, and usually suggest `place` or `align`.

## 14. Quick reference

```
pathway Name
  // model (exported to Antimony)
  R1: A + 2 B => C                 // irreversible; -> is reversible
  R2: C -> D [ATP -> ADP]          // cofactors in brackets
  R3: => A                         // source;  R4: D =>  is a sink
  R5: $X => A                      // $ marks a fixed species
  R6: A => B ; k1*A                // rate law after ;
  n1: I -| R1                      // inhibition (the name n1 is optional)
  X -o R2                          // activation
  k1 = 0.5                         // value or expression
  A is "Alpha"                     // label
  compartment cell { A, B, C }
  function f(x)                    // Antimony function, passed through
    2*x
  end

  // drawing (not exported)
  direction down                   // up, left, right
  collapse complexes               // E + S -> ES -> E + P drawn as S => P catalysed by E
  align row: B, C                  // or column
  place I left of R1               // right of, above, below; by N; at (x, y)
  cycle K clockwise: A, D, X       // counterclockwise
  style species { fill: #DCEBFA }  // groups: species, cofactors, reactions, regulations
  style R1 { stroke: firebrick; width: 2; route: straight; arrow: double }
  style n1 { route: straight; via: left }   // one named regulation
  style R2 { spread: 60 }          // wider cofactor arcs on R2
end
```

The formal grammar is in the [README](../README.md#grammar).

**Current limits**

- One copy of a repeated cofactor cannot be moved or styled on its own.
- A species belongs to one compartment; write transport with two species.
- Models built from many genuine multi-protein complexes (such as scaffold
  assembly models) still come out dense.
- Drawing is limited to 500 reactions.
