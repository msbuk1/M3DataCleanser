param(
    [Parameter(Mandatory = $true)]
    [string]$InstallerPath
)

$ErrorActionPreference = "Stop"
if (-not (Test-Path $InstallerPath)) { throw "Installer not found: $InstallerPath" }

Write-Host "Installing silently..."
$install = Start-Process -FilePath $InstallerPath -ArgumentList "/S" -Wait -PassThru
if ($install.ExitCode -ne 0) { throw "Installer exited with code $($install.ExitCode)" }

$uninstallEntry = Get-ItemProperty "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*" -ErrorAction SilentlyContinue |
    Where-Object { $_.DisplayName -eq "M3 Data Cleanser" } |
    Select-Object -First 1
$installDir = $null
if ($uninstallEntry -and $uninstallEntry.InstallLocation) {
    $installDir = $uninstallEntry.InstallLocation.Trim('"')
}

$exe = $null
if ($installDir) {
    $candidate = Join-Path $installDir "m3-data-cleanser.exe"
    if (Test-Path $candidate) { $exe = Get-Item $candidate }
}
if (-not $exe) {
    $exe = Get-ChildItem $env:LOCALAPPDATA -Filter "m3-data-cleanser.exe" -Recurse -ErrorAction SilentlyContinue |
        Sort-Object LastWriteTime -Descending |
        Select-Object -First 1
}
if (-not $exe) { throw "Installed executable not found under $env:LOCALAPPDATA" }

$installDir = $exe.Directory.FullName
$sidecar = Join-Path $installDir "data-cleanser.exe"
if (-not (Test-Path $sidecar)) { throw "Bundled Python sidecar missing: $sidecar" }

$sample = Get-ChildItem $installDir -Filter "items.csv" -Recurse -ErrorAction SilentlyContinue |
    Select-Object -First 1
if (-not $sample) { throw "Bundled sample resource missing under $installDir" }

Write-Host "Launching installed app..."
$app = Start-Process -FilePath $exe.FullName -WorkingDirectory $installDir -PassThru
$ready = $false
for ($i = 0; $i -lt 120; $i++) {
    Start-Sleep -Milliseconds 500
    $app.Refresh()
    if ($app.HasExited) { throw "Installed app exited before its window was ready" }
    if ($app.MainWindowTitle -like "M3 Data Cleanser*") {
        $ready = $true
        break
    }
}
if (-not $ready) { throw "Installed app window did not become ready within 60 seconds" }

Write-Host "App ready: $($app.MainWindowTitle)"
Write-Host "Executable: $($exe.FullName)"
Write-Host "Sidecar: $sidecar"
Write-Host "Sample: $($sample.FullName)"

$app.CloseMainWindow() | Out-Null
Start-Sleep -Seconds 2
if (-not $app.HasExited) { Stop-Process -Id $app.Id -Force }

$uninstaller = Join-Path $installDir "uninstall.exe"
if (-not (Test-Path $uninstaller)) { throw "Uninstaller not found: $uninstaller" }
Write-Host "Uninstalling silently..."
$uninstall = Start-Process -FilePath $uninstaller -ArgumentList "/S" -Wait -PassThru
if ($uninstall.ExitCode -ne 0) { throw "Uninstaller exited with code $($uninstall.ExitCode)" }

Write-Host "Phase 1 install/launch/uninstall smoke test passed."
