$ErrorActionPreference = "Stop"
$ProjectRoot = Split-Path -Parent $PSScriptRoot
$CudartDir = Join-Path $ProjectRoot "models\cuda12-runtime\nvidia\cuda_runtime\bin"
$SherpaDllDir = Join-Path $ProjectRoot "models\sherpa-cuda12\sherpa-onnx-v2.0.4-cuda-12.x-cudnn-9.x-onnxruntime1.28.2-win-x64-cuda\lib"
$CudaDllDir = Join-Path $ProjectRoot "training\.venv\Lib\site-packages\torch\lib"
$env:PATH = "$env:USERPROFILE\.cargo\bin;$CudartDir;$SherpaDllDir;$CudaDllDir;$env:PATH"

Write-Host "[TEST] Running Rust unit tests..." -ForegroundColor Cyan
Push-Location (Join-Path $ProjectRoot "desktop\src-tauri")
try {
    cargo test --lib
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
} finally {
    Pop-Location
}
