# PathwaySketch

<img src="examples/upper_glycolysis.svg" alt="Upper glycolysis drawn by PathwaySketch" align="right" width="230">

A small text language for drawing biochemical pathways. One script gives a figure
(SVG, PDF or TikZ) and a plain Antimony model.

**Try it in your browser, nothing to install: https://hsauro.github.io/pathwaysketch/**

**Download** the desktop app and command-line program for Windows, macOS or Linux
from the [releases page](https://github.com/hsauro/pathwaysketch/releases/latest).

**Antimony:** a PathwaySketch script is Antimony's reaction notation plus drawing
commands. Antimony cannot read a script directly, but PathwaySketch converts both
ways: it exports a script to a valid Antimony model (`-o model.ant`), and it reads
Antimony models. Only what the other side cannot hold is left out (drawing
commands one way; rules, events and annotations, kept as comments, the other).

**New here? Read the [manual](docs/manual.md)** (also as a [PDF](docs/manual.pdf)):
every statement explained with a small example and the figure it draws. This README is the short reference.

```
pathway Example
  HK:  Glucose => G6P [ATP => ADP]
  PGI: G6P -> F6P
  G6P -| HK
end
```

## Use

```
cargo build --release
target\release\pathwaysketch examples\upper_glycolysis.pds              (writes the .svg)
target\release\pathwaysketch examples\upper_glycolysis.pds -o glyc.svg
target\release\pathwaysketch examples\upper_glycolysis.pds -o glyc.ant  (Antimony)
target\release\pathwaysketch examples\upper_glycolysis.pds -o glyc.tikz (TikZ picture)
target\release\pathwaysketch examples\upper_glycolysis.pds -o glyc.tex  (LaTeX document)
target\release\pathwaysketch examples\upper_glycolysis.pds -o glyc.pdf  (PDF, needs LaTeX)
```

The output extension picks the format. A `.tikz` file is a `tikzpicture` to
`\input` in a document that loads `tikz`; its text uses the document's sans-serif
font. A `.tex` file is a complete document that compiles with `pdflatex`, using
Helvetica to match the layout's text widths.

**PDF output needs LaTeX.** A `.pdf` is made by running `pdflatex` on the `.tex`
document, so TeX Live or MiKTeX must be installed, with the `tikz`, `standalone`
and `helvet` packages (all part of a normal installation). Without LaTeX the
program stops with a message saying so; write `.svg` instead, or `.tex` to compile
on another computer. If `pdflatex` is installed but not on the PATH, set the
environment variable `PATHWAYSKETCH_LATEX` to its full path.

An existing output file is replaced. Errors are reported as `file:line:column`.

## Editor

```
pathwaysketch edit glycolysis.pds
```

opens an editor in your browser: the script on the left, the figure on the right,
redrawn as you type. Errors are listed under the script; click one to go to its
line. Save (Ctrl+S) writes the file. **Open Sketch** loads another script into the
editor (Save still writes the file the editor was started with). The page can
also export SVG, PDF and Antimony, import an Antimony model, and load the examples. For LaTeX it offers
both kinds of TikZ: **TikZ picture** (a `tikzpicture` to paste or `\input` into your
own document; **Copy TikZ** puts it on the clipboard) and **TikZ document** (a
complete document that compiles on its own).

- A file that does not exist yet is created when you first save.
- `pathwaysketch edit model.ant` imports the model into `model.pds` and edits that.
- The editor runs on this computer only (127.0.0.1). The address it prints holds a
  random key, so other web pages cannot use it. Stop it with Ctrl+C.
- `--no-browser` prints the address without opening a browser.

## Desktop app

The editor is also a desktop application with its own window (no browser).
Ready-made programs for Windows, macOS and Linux are on the
[releases page](https://github.com/hsauro/pathwaysketch/releases/latest); to build it
yourself:

```
cargo build -p pathwaysketch-desktop --release
target\release\pathwaysketch-desktop examples\mapk_cascade.pds
```

It has everything the browser editor has: the script with line numbers and errors
you can click, the live figure (drag to move, Ctrl+wheel to zoom), New, Open
Sketch, Save and Save As, the exports (including PDF with LaTeX) and Copy TikZ,
Import Antimony, the examples, and links to the manual. It asks before unsaved
changes are lost. It is built with [egui](https://github.com/emilk/egui) as a
separate crate (`desktop/`), so the library and command-line program keep no
outside dependencies, and it runs on Windows, macOS and Linux.

## Web version

The same editor also runs entirely in a web browser, with the drawing engine
compiled to WebAssembly. Nothing is installed and nothing is sent anywhere: the
script stays in your browser.

- **Save** downloads the script; **Open Sketch** and **Import Antimony** read files
  from your computer. The browser keeps your script between visits.
- Everything else works as in the desktop editor, except PDF, which needs LaTeX:
  use SVG, or the TikZ document and compile it yourself.
- Build it with `sh web/build.sh` (or `web\build.ps1` on Windows); it needs the
  `wasm32-unknown-unknown` Rust target and writes the site to `site/`.
  `node web/test-wasm.mjs site/pathwaysketch.wasm examples` checks that the web
  engine draws every example exactly as the desktop program does.
- `.github/workflows/pages.yml` builds the site and publishes it on GitHub Pages
  whenever `main` changes.

## Antimony import

An Antimony model (`.ant`, `.antimony`, or any file with `--antimony`) can be drawn
directly, or turned into a script to adjust the layout:

```
pathwaysketch examples\glycolysis_model.ant -o glycolysis_model.pds   (script to edit)
pathwaysketch examples\glycolysis_model.ant                           (figure)
```

- **Kept:** reactions, rate laws, regulation (`-|`, `-o`), species, compartments, fixed
  species, values, functions, and display names of species and compartments.
- **Cofactors:** ATP, ADP, NAD(H), NADP(H), CoA, Pi, H2O, CO2 and similar species are
  put in `[...]`, matched without case and ignoring suffixes such as `_c`. A side
  whose species are all cofactors keeps them in the main flow. `--cofactors A,B,C`
  replaces the list; `--cofactors none` turns it off.
- **Regulators from rate laws:** a species in a rate law that is not a reactant or
  product is drawn as an activator if it multiplies the rate, or an inhibitor if it
  only divides it; these lines are marked `// from the rate law`.
- **Comments in the script:** rate-law species whose effect is unclear,
  interactions that cannot be drawn (`-(`), species in no reaction, and statements
  with no counterpart such as rules and events.
- **Left out:** annotations (units, SBO terms, links, notes) and reaction display
  names, which are often long. `--ids` also leaves out species display names.
- In a model with several modules, the one marked `*` is read, or else the last one.
  Submodels are not supported.

Exporting the script gives the same reactions, rate laws and stoichiometry as the
original, as checked with libAntimony on BioModels conversions. What is kept
only as comments (rules, events) is not exported.

## Grammar

One statement per line. `//` starts a comment. Names are case-sensitive.
Statements can be in any order.

```
file        = "pathway" ID NL { [ statement ] NL } "end" [ NL ]

statement   = reaction | regulation | label | compartment | assignment   // model
            | function
            | direction | place | align | cycle | style | collapse       // drawing

// ---- Model: exported to Antimony ----
reaction    = ID ":" side arrow side [ cofactors ] [ ";" [ rate ] ]
cofactors   = "[" side arrow side "]"
side        = [ term { "+" term } ]          // may be empty: source or sink
term        = [ NUMBER ] [ "$" ] ID          // $ = fixed species
arrow       = "->" | "=>"                    // reversible | irreversible
rate        = text to end of line            // passed through, not interpreted

regulation  = [ ID ":" ] ID ( "-|" | "-o" ) ID   // optional name, species, reaction
label       = ID "is" STRING                 // species, reaction or compartment
compartment = "compartment" ID [ "{" ID { "," ID } "}" ]
assignment  = ID "=" expression            // passed through, like a rate
function    = "function" text NL { text NL } "end"
                                             // an Antimony function, passed through

// ---- Drawing: dropped on export ----
direction   = "direction" ( "down" | "up" | "left" | "right" )
collapse    = "collapse" "complexes"     // draw E + S -> ES -> E + P as S => P, catalysed by E
place       = "place" ID ( relation ID [ "by" NUMBER ]
                         | "at" "(" NUMBER "," NUMBER ")" )
relation    = "left" "of" | "right" "of" | "above" | "below"
align       = "align" ( "row" | "column" ) ":" ID "," ID { "," ID }
cycle       = "cycle" ID [ "clockwise" | "counterclockwise" ] ":"
              ID "," ID "," ID { "," ID }
style       = "style" ( ID | "species" | "reactions" | "cofactors"
                        | "regulations" )
              "{" [ property { ";" property } [ ";" ] ] "}"
property    = ID ":" value
value       = ID | NUMBER | COLOR

ID          = letter or "_", then letters, digits, "_"
NUMBER      = decimal, optional "-" and exponent
COLOR       = "#" followed by 6 hex digits
```

Style properties:

| Property | Value | Applies to |
|---|---|---|
| `fill` | color name, `#RRGGBB` or `none` | species, cofactors |
| `stroke` | same | all |
| `width` | line width | all |
| `font` | font size | all |
| `shape` | `rounded`, `rect`, `ellipse`, `none` | species, cofactors |
| `arrow` | `single`, `double` | reactions |
| `route` | `straight`, `curved`; `direct` for regulations | reactions, regulations |
| `via` | `left`, `right`, `above`, `below` | regulations |
| `spread` | how wide the cofactor arcs are, in pixels (24) | reactions |

A style for one name wins over a style for a whole group. A regulation can be
named (`w1: Wee1 -o Inh`) and then styled on its own, for example
`style w1 { route: straight; via: right }` to take its line around the right side. A reaction's style also
applies to the regulation lines that end at it.

`route` chooses between curves and horizontal and vertical lines:

```
style R5 { route: straight }            // one reaction
style reactions { route: straight }     // all reactions
style regulations { route: curved }     // all regulation lines
```

- For reactions the default is `curved`. `straight` matters for a reaction that has
  to go around something, such as one that skips several steps. It does not change
  a branch that has a clear way, or a step on a `cycle`.
- For regulation the default is `straight`. It applies to lines that start at a
  species in the main flow, such as feedback and feedforward.

## Rules

- Species are declared by use. Species, reactions and compartments share one
  set of names, and names that Antimony reserves are refused.
- The arrow inside `[...]` must match the reaction's arrow.
- Each species in `[...]` is drawn as its own copy. So is a regulator, unless it
  also takes part in a reaction outside brackets. All copies export as one species.
- `align` and `cycle` take species that appear in a reaction outside brackets.
  `align` draws them in the order listed. The first species of a `cycle` is at the top.
- `cycle` only arranges species. The reactions must be written separately.
- `place ... by` is the distance between centers. Without it the boxes are 45 apart.
- `place ... at (x, y)`: units are pixels, y points down, and (0, 0) is the top
  left corner of the automatic layout.
- A species in a main reaction can only be placed next to another such species.
  Copies can also be placed next to a reaction, if there is just one copy.
- A species can be positioned by only one statement.
- Two reactions that undo each other (X => Xp, Xp => X) are drawn as two arcs. A
  chain of such forms becomes a row, and a part of the network that another part
  activates (`-o`) goes below it, as in a kinase cascade.
- A reversible reaction is drawn with two arrowheads, but its cofactor arc shows
  only the written direction. `arrow` changes both.

## Current limits

- A single copy of a repeated cofactor cannot be moved or styled.
- Species only have one compartment; write transport with two species.
- A compartment is outlined as one box around its species. If another species
  falls inside that box, the outline is left out with a warning.
- Text widths are estimated for Helvetica/Arial. In a `.tikz` picture with another
  font, labels can be slightly wider or narrower than their boxes.
- Drawing is limited to 500 reactions (300 take about a second to lay out).
- Models built from many genuine multi-protein complexes (such as scaffold
  assembly models) still come out dense. Enzyme mechanisms written step by step
  (E + S -> ES -> E + P) are fine with `collapse complexes`.

## Code

`lexer` and `parser` produce statements (`ast`), `model` checks them, `antimony`
exports the result, and `layout` turns it into shapes (`scene`) that `svg` writes.
A new output format only has to handle the few shapes in `scene.rs`.

`cargo test` runs the tests.

The PDF manual is rebuilt from `docs/manual.md` with pandoc and LaTeX, which also
writes `docs/manual.tex`; the figures are PathwaySketch's own TikZ (`docs/img/*.tikz`):
`powershell -ExecutionPolicy Bypass -File docs\build-pdf.ps1` on Windows, or
`sh docs/build-pdf.sh` on Linux, macOS or Git Bash.

## License

MIT; see [LICENSE](LICENSE).
