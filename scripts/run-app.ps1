$ErrorActionPreference = "Stop"
$ProjectRoot = Split-Path -Parent $PSScriptRoot
Set-Location $ProjectRoot

$ExePath = Join-Path $ProjectRoot "desktop\src-tauri\target\release\tasbeehplus-desktop.exe"
if (-not (Test-Path $ExePath)) {
    & (Join-Path $PSScriptRoot "build-app.ps1")
}

$CudartDir = Join-Path $ProjectRoot "models\cuda12-runtime\nvidia\cuda_runtime\bin"
$SherpaDllDir = Join-Path $ProjectRoot "models\sherpa-cuda12\sherpa-onnx-v2.0.4-cuda-12.x-cudnn-9.x-onnxruntime1.28.2-win-x64-cuda\lib"
$CudaDllDir = Join-Path $ProjectRoot "training\.venv\Lib\site-packages\torch\lib"
$env:TASBEEHPLUS_ROOT = $ProjectRoot
$env:PATH = "$CudartDir;$SherpaDllDir;$CudaDllDir;$env:PATH"

Write-Host "[RUN] Launching TasbeehPlus (Rust + Tauri v2 + CUDA 12 GPU)..." -ForegroundColor Green
Start-Process -FilePath $ExePath -WorkingDirectory $ProjectRoot
