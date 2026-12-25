PathwaySketch: a small text language for drawing biochemical pathways.
Try it in your browser with nothing to install: https://hsauro.github.io/pathwaysketch/

## Downloads

Each archive contains two programs, the manual (PDF) and the examples:

- `pathwaysketch-desktop`: the editor in its own window, with the live figure.
- `pathwaysketch`: the command-line program (`pathwaysketch model.pds -o fig.svg`).

| System | File |
|---|---|
| Windows (64-bit) | `pathwaysketch-windows-x86_64.zip` |
| macOS (Apple Silicon and Intel) | `pathwaysketch-macos-universal.tar.gz` |
| Linux (64-bit) | `pathwaysketch-linux-x86_64.tar.gz` |

The programs are not signed, so the system may warn the first time:

- **Windows:** if SmartScreen says "Windows protected your PC", choose *More info*,
  then *Run anyway*.
- **macOS:** right-click the program and choose *Open*, or run
  `xattr -d com.apple.quarantine pathwaysketch-desktop` in Terminal.
- **Linux:** the desktop app needs a graphical session (X11 or Wayland).

PDF export needs LaTeX (TeX Live or MiKTeX). Everything else works on its own.
