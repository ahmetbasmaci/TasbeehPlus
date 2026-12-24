$ErrorActionPreference = "Stop"
$ProjectRoot = Split-Path -Parent $PSScriptRoot
Set-Location $ProjectRoot

$ExePath = Join-Path $ProjectRoot "desktop\src-tauri\target\release\tasbeehplus-desktop.exe"
if (-not (Test-Path $ExePath)) {
    & (Join-Path $PSScriptRoot "build-app.ps1")
}

$SherpaCpuDllDir = Join-Path $ProjectRoot "models\sherpa-cpu\sherpa-onnx-v2.0.4-win-x64-shared-MD-Release-no-tts-lib\lib"
$env:TASBEEHPLUS_ROOT = $ProjectRoot
if (Test-Path $SherpaCpuDllDir) {
    $env:PATH = "$SherpaCpuDllDir;$env:PATH"
}

Write-Host "[RUN] Launching TasbeehPlus v3.0 (Universal CPU — Works on ANY Windows PC)..." -ForegroundColor Green
Start-Process -FilePath $ExePath -WorkingDirectory $ProjectRoot
