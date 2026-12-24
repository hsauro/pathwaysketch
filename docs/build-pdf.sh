#!/bin/sh
# Builds docs/manual.pdf from docs/manual.md.
# Needs pandoc, and Microsoft Edge or Google Chrome for printing.
# Run from the project folder:  sh docs/build-pdf.sh
set -e
cd "$(dirname "$0")"

browser=""
for b in "/c/Program Files (x86)/Microsoft/Edge/Application/msedge.exe" \
         "/c/Program Files/Google/Chrome/Application/chrome.exe" \
         "$(command -v msedge || true)" "$(command -v google-chrome || true)" "$(command -v chromium || true)"; do
  if [ -n "$b" ] && [ -x "$b" ]; then browser="$b"; break; fi
done
[ -n "$browser" ] || { echo "Edge or Chrome is needed to print the PDF" >&2; exit 1; }

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# Images are embedded, and the fold-out sections are printed open.
pandoc manual.md -f gfm -t html5 --standalone --embed-resources --resource-path=. \
  --css=print.css --metadata title="PathwaySketch manual" -V title= -o "$work/manual.html"
sed -i 's/<details>/<details open>/g' "$work/manual.html"

# Windows programs need Windows paths when this runs under Git Bash.
winpath() { if command -v cygpath >/dev/null 2>&1; then cygpath -m "$1"; else echo "$1"; fi; }
out="$(winpath "$(pwd)/manual.pdf")"
html="$(winpath "$work/manual.html")"
rm -f manual.pdf

"$browser" --headless --disable-gpu --no-pdf-header-footer --user-data-dir="$(winpath "$work/profile")" \
  --print-to-pdf="$out" "file:///$html" 2>/dev/null || true
[ -s manual.pdf ] || { echo "the browser did not write docs/manual.pdf" >&2; exit 1; }
echo "wrote docs/manual.pdf"
