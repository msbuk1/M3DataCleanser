$ErrorActionPreference = "Stop"

$root = Split-Path -Parent $PSScriptRoot
$release = Join-Path $root "src-tauri\target\release"
$reportDir = Join-Path $root ".build"
New-Item -ItemType Directory -Force -Path $reportDir | Out-Null

$installer = Get-ChildItem (Join-Path $release "bundle\nsis\*-setup.exe") -ErrorAction SilentlyContinue |
    Sort-Object LastWriteTime -Descending |
    Select-Object -First 1
if (-not $installer) {
    throw "No NSIS installer found under $release\bundle\nsis"
}

$main = Join-Path $release "m3-data-cleanser.exe"
$sidecar = Get-ChildItem (Join-Path $release "data-cleanser*.exe") -ErrorAction SilentlyContinue |
    Sort-Object LastWriteTime -Descending |
    Select-Object -First 1
if (-not (Test-Path $main)) { throw "Main executable not found: $main" }
if (-not $sidecar) { throw "Bundled Python sidecar not found next to the main executable" }

$paths = @($installer.FullName, $main, $sidecar.FullName)
$rows = foreach ($path in $paths) {
    $item = Get-Item $path
    [pscustomobject]@{
        name = $item.Name
        path = $item.FullName
        bytes = $item.Length
        megabytes = [math]::Round($item.Length / 1MB, 2)
        sha256 = (Get-FileHash $path -Algorithm SHA256).Hash
    }
}

$report = [pscustomobject]@{
    generated_at = (Get-Date).ToString("o")
    target = "x86_64-pc-windows-msvc"
    installer_mode = "NSIS per-user"
    webview2_mode = "downloadBootstrapper"
    files = $rows
}
$reportPath = Join-Path $reportDir "bundle-report.json"
$report | ConvertTo-Json -Depth 4 | Set-Content $reportPath -Encoding UTF8

$rows | Format-Table name, megabytes, sha256 -AutoSize
Write-Host "Report: $reportPath"
