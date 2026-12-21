$ErrorActionPreference = "Stop"
$ProjectRoot = Split-Path -Parent $PSScriptRoot
$PyExe = Join-Path $ProjectRoot "training\.venv\Scripts\python.exe"

if (-not (Test-Path $PyExe)) {
    throw "Python training venv not found at $PyExe"
}

Write-Host "[SEGMENT] Segmenting raw audio recordings..." -ForegroundColor Cyan
& $PyExe (Join-Path $ProjectRoot "training\segment_audio.py")
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
