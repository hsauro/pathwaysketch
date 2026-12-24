#!/bin/sh
# Builds docs/manual.tex and docs/manual.pdf from docs/manual.md.
# Needs pandoc and LaTeX (TeX Live or MiKTeX); no browser is used.
# The figures are PathwaySketch's own TikZ output, kept in docs/img/*.tikz.
# Run from the project folder:  sh docs/build-pdf.sh  (on Windows use docs\build-pdf.ps1)
set -e
cd "$(dirname "$0")"
for tool in pandoc pdflatex; do
  command -v "$tool" >/dev/null 2>&1 || { echo "$tool is needed to build the PDF manual" >&2; exit 1; }
done

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
# pdflatex on Windows needs a Windows path for its output folder.
outdir="$work"
if command -v cygpath >/dev/null 2>&1; then outdir=$(cygpath -m "$work"); fi

pandoc manual.md -f gfm --lua-filter=tikz-figures.lua --standalone -H latex-header.tex \
  -V geometry:a4paper,margin=2cm -V fontsize=11pt -V colorlinks=true \
  -V linkcolor=blue -V urlcolor=blue --metadata title="PathwaySketch manual" -V title= -o manual.tex
# Twice, so that links to sections resolve.
for run in 1 2; do
  if ! pdflatex -interaction=nonstopmode -halt-on-error -output-directory="$outdir" manual.tex >/dev/null; then
    grep -A3 '^!' "$work/manual.log" | head -8 >&2
    echo "pdflatex failed; see the lines above" >&2
    exit 1
  fi
done
cp "$work/manual.pdf" manual.pdf
echo "wrote docs/manual.tex and docs/manual.pdf"
