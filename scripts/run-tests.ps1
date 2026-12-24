$ErrorActionPreference = "Stop"
$ProjectRoot = Split-Path -Parent $PSScriptRoot
$SherpaCpuDllDir = Join-Path $ProjectRoot "models\sherpa-cpu\sherpa-onnx-v2.0.4-win-x64-shared-MD-Release-no-tts-lib\lib"
$env:TASBEEHPLUS_ROOT = $ProjectRoot
$env:PATH = "$env:USERPROFILE\.cargo\bin;$SherpaCpuDllDir;$env:PATH"

Write-Host "[TEST] Running Rust universal CPU unit tests..." -ForegroundColor Cyan
Push-Location (Join-Path $ProjectRoot "desktop\src-tauri")
try {
    # Build test binary first, then place universal CPU DLLs beside the test exe so Windows
    # does not pick up Windows 11's inbox System32\onnxruntime.dll (v1.17) before %PATH%!
    cargo test --lib --no-run
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

    $testExes = Get-ChildItem -Path "target\debug" -Recurse -Filter "tasbeehplus_desktop_lib*.exe" -ErrorAction SilentlyContinue
    foreach ($exe in $testExes) {
        Get-ChildItem -Path $SherpaCpuDllDir -Filter "*.dll" | ForEach-Object {
            Copy-Item $_.FullName -Destination $exe.DirectoryName -Force
        }
    }

    cargo test --lib -- --nocapture
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
} finally {
    Pop-Location
}
