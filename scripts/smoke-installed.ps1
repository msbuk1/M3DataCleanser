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
    Where-Object {
        $_.DisplayName -like "M3 Migration Workbench*" -or
        $_.DisplayName -like "M3 Data Cleanser*"
    } |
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

$targetCatalogue = Get-ChildItem $installDir -Filter "CRS610.json" -Recurse -ErrorAction SilentlyContinue |
    Select-Object -First 1
if (-not $targetCatalogue) { throw "Bundled target catalogue missing under $installDir" }

Write-Host "Checking installed Python sidecar..."
$smokeDir = Join-Path $env:TEMP ("m3-sidecar-smoke-" + [guid]::NewGuid())
New-Item -ItemType Directory -Force -Path $smokeDir | Out-Null
try {
    $tablePath = Join-Path $smokeDir "items.parquet"
    $cleanedPath = Join-Path $smokeDir "items-cleaned.parquet"
    $issuesPath = Join-Path $smokeDir "items-issues.parquet"
    $readyPath = Join-Path $smokeDir "M3_READY_items.csv"
    $errorsPath = Join-Path $smokeDir "ERRORS_items.xlsx"
    $readRequest = [ordered]@{
        id = "read"
        op = "read_table"
        path = $sample.FullName
        output_path = $tablePath
    } | ConvertTo-Json -Compress
    $applyRequest = [ordered]@{
        id = "apply"
        op = "apply_plan"
        path = $tablePath
        output_path = $cleanedPath
        payload = [ordered]@{
            issues_path = $issuesPath
            plan = [ordered]@{
                schema_version = 1
                version = 1
                updated_at = 0
                notes = "packaging smoke"
                steps = @(
                    [ordered]@{
                        id = "s1"
                        op = "trim"
                        label = "Trim description"
                        column = "DESC"
                        params = [ordered]@{ mode = "both" }
                        enabled = $true
                        note = ""
                    }
                )
            }
        }
    } | ConvertTo-Json -Compress -Depth 10
    $exportRequest = [ordered]@{
        id = "export"
        op = "export_validation"
        path = ""
        payload = [ordered]@{
            clean_path = $cleanedPath
            issues_path = $issuesPath
            ready_path = $readyPath
            errors_path = $errorsPath
            metadata = [ordered]@{
                target_id = "MMS200_Basic"
                source_sha256 = "smoke"
                plan_version = 1
                mapping_version = 1
                company = "001"
                division = "001"
                metadata_source = "template"
            }
        }
    } | ConvertTo-Json -Compress -Depth 10
    $requests = @('{"id":"ping","op":"ping"}', $readRequest, $applyRequest, $exportRequest) -join "`n"
    $responses = $requests | & $sidecar 2>$null
    $responseText = ($responses | Out-String)
    if ($responseText -notmatch '"ready"\s*:\s*true') {
        throw "Installed sidecar did not answer ping: $responseText"
    }
    if ($responseText -notmatch '"row_count"') {
        throw "Installed sidecar did not read the bundled sample: $responseText"
    }
    if ($responseText -notmatch '"steps"') {
        throw "Installed sidecar did not apply a plan: $responseText"
    }
    if ($responseText -notmatch '"ready_path"') {
        throw "Installed sidecar did not export a review workbook: $responseText"
    }
    if (-not (Test-Path $tablePath)) {
        throw "Installed sidecar did not write the sample Parquet table"
    }
    if (-not (Test-Path $cleanedPath)) {
        throw "Installed sidecar did not write the cleaned Parquet table"
    }
    if (-not (Test-Path $issuesPath)) {
        throw "Installed sidecar did not write the issues Parquet table"
    }
    if (-not (Test-Path $readyPath)) {
        throw "Installed sidecar did not write the ready CSV"
    }
    if (-not (Test-Path $errorsPath)) {
        throw "Installed sidecar did not write the ERRORS workbook"
    }
}
finally {
    Remove-Item $smokeDir -Recurse -Force -ErrorAction SilentlyContinue
}

Write-Host "Launching installed app..."
$app = Start-Process -FilePath $exe.FullName -WorkingDirectory $installDir -PassThru
$ready = $false
for ($i = 0; $i -lt 120; $i++) {
    Start-Sleep -Milliseconds 500
    $app.Refresh()
    if ($app.HasExited) { throw "Installed app exited before its window was ready" }
    if ($app.MainWindowTitle -like "M3 Migration Workbench*" -or $app.MainWindowTitle -like "M3 Data Cleanser*") {
        $ready = $true
        break
    }
}
if (-not $ready) { throw "Installed app window did not become ready within 60 seconds" }

Write-Host "App ready: $($app.MainWindowTitle)"
Write-Host "Executable: $($exe.FullName)"
Write-Host "Sidecar: $sidecar"
Write-Host "Sample: $($sample.FullName)"
Write-Host "Target catalogue: $($targetCatalogue.FullName)"

$app.CloseMainWindow() | Out-Null
Start-Sleep -Seconds 2
if (-not $app.HasExited) { Stop-Process -Id $app.Id -Force }

$uninstaller = Join-Path $installDir "uninstall.exe"
if (-not (Test-Path $uninstaller)) { throw "Uninstaller not found: $uninstaller" }
Write-Host "Uninstalling silently..."
$uninstall = Start-Process -FilePath $uninstaller -ArgumentList "/S" -Wait -PassThru
if ($uninstall.ExitCode -ne 0) { throw "Uninstaller exited with code $($uninstall.ExitCode)" }

Write-Host "Packaging install/launch/uninstall smoke test passed."
