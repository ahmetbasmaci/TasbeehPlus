$ErrorActionPreference = "Stop"
$ProjectRoot = Split-Path -Parent $PSScriptRoot
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"

Write-Host "[BUILD] Building React + Tailwind RTL Frontend..." -ForegroundColor Cyan
Push-Location (Join-Path $ProjectRoot "desktop")
try {
    pnpm build
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
} finally {
    Pop-Location
}

Write-Host "[BUILD] Building Rust + Tauri v2 Release Binary..." -ForegroundColor Cyan
Push-Location (Join-Path $ProjectRoot "desktop\src-tauri")
try {
    cargo build --release
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
} finally {
    Pop-Location
}

Write-Host "[DONE] Built TasbeehPlus Rust Desktop App successfully." -ForegroundColor Green
