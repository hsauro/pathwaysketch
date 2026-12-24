#!/bin/sh
# Builds the web version into site/: index.html (the editor page in web mode)
# and pathwaysketch.wasm (the drawing engine). Serve the folder with any web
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
echo "wrote site/index.html and site/pathwaysketch.wasm"
