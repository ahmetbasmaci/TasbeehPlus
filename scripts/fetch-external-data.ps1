$ErrorActionPreference = "Stop"
$ProjectRoot = Split-Path -Parent $PSScriptRoot
$PyExe = Join-Path $ProjectRoot "training\.venv\Scripts\python.exe"

if (-not (Test-Path $PyExe)) {
    throw "Python training venv not found at $PyExe"
}

Write-Host "[DATA] Fetching external Arabic datasets and synthesizing multi-voice Dhikr clips..." -ForegroundColor Cyan
& $PyExe (Join-Path $ProjectRoot "training\fetch_external_data.py")
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
