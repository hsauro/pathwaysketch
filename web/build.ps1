# Builds the web version into site\: index.html (the editor page in web mode),
# pathwaysketch.wasm (the drawing engine), and the manual as manual.html (made
# with pandoc) and manual.pdf. Serve the folder with any web
# server, or publish it on GitHub Pages.
# Needs Rust with the wasm32-unknown-unknown target:
#   rustup target add wasm32-unknown-unknown
# Run from the project folder:  powershell -ExecutionPolicy Bypass -File web\build.ps1
$ErrorActionPreference = 'Stop'
Push-Location (Join-Path $PSScriptRoot '..')
try {
    & cargo rustc --lib --release --target wasm32-unknown-unknown --crate-type cdylib
    if ($LASTEXITCODE -ne 0) { throw "cargo failed" }
    New-Item -ItemType Directory -Force -Path site | Out-Null
    Copy-Item target\wasm32-unknown-unknown\release\pathwaysketch.wasm site\ -Force
    $page = [IO.File]::ReadAllText((Resolve-Path src\editor.html)).Replace('"__MODE__"', '"web"')
    if (-not $page.Contains('const MODE = "web"')) { throw "could not set web mode in index.html" }
    [IO.File]::WriteAllText((Join-Path (Resolve-Path site) 'index.html'), $page, (New-Object Text.UTF8Encoding $false))
    # The manual, as a web page (needs pandoc) and as the PDF.
    Copy-Item docs\manual.pdf site\ -Force
    if (Get-Command pandoc -ErrorAction SilentlyContinue) {
        & pandoc docs/manual.md -f gfm -t html5 --standalone --embed-resources --resource-path=docs `
            --css=docs/manual.css --include-before-body=docs/manual-top.html --lua-filter=docs/web-links.lua `
            --metadata title="PathwaySketch manual" -V title= -o site/manual.html
        if ($LASTEXITCODE -ne 0) { throw "pandoc failed" }
    } else {
        Write-Warning "pandoc not found: site\manual.html not built"
    }
    Write-Output "wrote site\index.html, site\pathwaysketch.wasm, site\manual.pdf and site\manual.html"
} finally {
    Pop-Location
}
