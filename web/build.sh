#!/bin/sh
# Builds the web version into site/: index.html (the editor page in web mode),
# pathwaysketch.wasm (the drawing engine), and the manual as manual.html (made
# with pandoc) and manual.pdf. Serve the folder with any web
# server, or publish it on GitHub Pages.
# Needs Rust with the wasm32-unknown-unknown target:
#   rustup target add wasm32-unknown-unknown
# Run from the project folder:  sh web/build.sh   (on Windows: web\build.ps1)
set -e
cd "$(dirname "$0")/.."
cargo rustc --lib --release --target wasm32-unknown-unknown --crate-type cdylib
mkdir -p site
cp target/wasm32-unknown-unknown/release/pathwaysketch.wasm site/
sed 's/"__MODE__"/"web"/' src/editor.html > site/index.html
grep -q 'const MODE = "web"' site/index.html || { echo "could not set web mode in index.html" >&2; exit 1; }
# The manual, as a web page (needs pandoc) and as the PDF.
cp docs/manual.pdf site/
if command -v pandoc >/dev/null 2>&1; then
  pandoc docs/manual.md -f gfm -t html5 --standalone --embed-resources --resource-path=docs \
    --css=docs/manual.css --include-before-body=docs/manual-top.html --lua-filter=docs/web-links.lua \
    --metadata title="PathwaySketch manual" -V title= -o site/manual.html
else
  echo "pandoc not found: site/manual.html not built" >&2
fi
echo "wrote site/index.html, site/pathwaysketch.wasm, site/manual.pdf and site/manual.html"
