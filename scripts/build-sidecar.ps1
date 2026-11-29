$ErrorActionPreference = "Stop"

$root = Split-Path -Parent $PSScriptRoot
$triple = (& rustc --print host-tuple).Trim()
if (-not $triple) {
    throw "Could not determine the Rust target triple"
}

$build = Join-Path $root ".build\pyinstaller"
$dist = Join-Path $root "src-tauri\binaries"
$extension = if ($env:OS -eq "Windows_NT") { ".exe" } else { "" }
$built = Join-Path $dist "data-cleanser$extension"
$target = Join-Path $dist "data-cleanser-$triple$extension"

New-Item -ItemType Directory -Force -Path $build, $dist | Out-Null
if (Test-Path $target) { Remove-Item $target -Force }

Push-Location $root
try {
    python -m PyInstaller `
        --noconfirm `
        --onefile `
        --name data-cleanser `
        --distpath $dist `
        --workpath (Join-Path $build "work") `
        --specpath $build `
        --hidden-import openpyxl `
        --hidden-import recipes `
        --hidden-import export `
        --hidden-import pyarrow `
        --exclude-module PySide6 `
        --exclude-module PyQt5 `
        --exclude-module PyQt6 `
        (Join-Path $root "python_adapter\adapter.py")
    if (-not (Test-Path $built)) { throw "PyInstaller did not produce $built" }
    Move-Item $built $target -Force
    Write-Host "Built sidecar: $target"
}
finally {
    Pop-Location
}
