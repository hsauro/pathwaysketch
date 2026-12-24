# Builds the web version into site\: index.html (the editor page in web mode)
# and pathwaysketch.wasm (the drawing engine). Serve the folder with any web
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
    Write-Output "wrote site\index.html and site\pathwaysketch.wasm"
} finally {
    Pop-Location
}
