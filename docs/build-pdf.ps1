# Builds docs\manual.tex and docs\manual.pdf from docs\manual.md (Windows PowerShell).
# Needs pandoc and LaTeX (MiKTeX or TeX Live); no browser is used.
# The figures are PathwaySketch's own TikZ output, kept in docs\img\*.tikz.
# Run from the project folder:  powershell -ExecutionPolicy Bypass -File docs\build-pdf.ps1
# (docs/build-pdf.sh does the same with sh on Linux, macOS or Git Bash.)
$ErrorActionPreference = 'Stop'
foreach ($tool in 'pandoc', 'pdflatex') {
    if (-not (Get-Command $tool -ErrorAction SilentlyContinue)) { throw "$tool is needed to build the PDF manual" }
}

Push-Location $PSScriptRoot
$work = Join-Path ([IO.Path]::GetTempPath()) ("pathwaysketch-pdf-" + [guid]::NewGuid())
New-Item -ItemType Directory -Path $work | Out-Null
try {
    & pandoc manual.md -f gfm --lua-filter=tikz-figures.lua --standalone -H latex-header.tex `
        -V geometry:a4paper,margin=2cm -V fontsize=11pt -V colorlinks=true `
        -V linkcolor=blue -V urlcolor=blue --metadata title="PathwaySketch manual" -V title= -o manual.tex
    if ($LASTEXITCODE -ne 0) { throw "pandoc failed" }
    # Twice, so that links to sections resolve.
    foreach ($run in 1, 2) {
        & pdflatex -interaction=nonstopmode -halt-on-error "-output-directory=$work" manual.tex | Out-Null
        if ($LASTEXITCODE -ne 0) {
            Get-Content (Join-Path $work 'manual.log') | Select-String -Pattern '^!' -Context 0, 3 | Select-Object -First 3
            throw "pdflatex failed; see the lines above"
        }
    }
    Copy-Item (Join-Path $work 'manual.pdf') manual.pdf -Force
    Write-Output "wrote docs\manual.tex and docs\manual.pdf"
} finally {
    Pop-Location
    Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
}
