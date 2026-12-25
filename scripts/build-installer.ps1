# Packs the built app, its speech models and the Visual C++ runtime into one setup file for other computers.
# Run build-app.ps1 first. The resources live in installer.conf.json, not in tauri.conf.json: a normal build
# would copy them next to the exe, and the app would then take target\release for its own folder.
$ErrorActionPreference = "Stop"
$ProjectRoot = Split-Path -Parent $PSScriptRoot
$Tauri = Join-Path $ProjectRoot "desktop\src-tauri"
$Staging = Join-Path $Tauri "target\installer-files"

if (-not (Test-Path (Join-Path $Tauri "target\release\tasbeehplus-desktop.exe"))) {
    throw "Build the app first: scripts\build-app.ps1"
}

New-Item -ItemType Directory -Force $Staging | Out-Null
$Sherpa = Join-Path $ProjectRoot "models\sherpa-cpu\sherpa-onnx-v2.0.4-win-x64-shared-MD-Release-no-tts-lib\lib"
foreach ($dll in "onnxruntime.dll", "onnxruntime_providers_shared.dll", "sherpa-onnx-c-api.dll") {
    Copy-Item (Join-Path $Sherpa $dll) $Staging -Force
}
$Crt = Get-ChildItem "$env:ProgramFiles\Microsoft Visual Studio\*\*\VC\Redist\MSVC\*\x64\Microsoft.VC*.CRT" -Directory |
    Sort-Object FullName | Select-Object -Last 1
if (-not $Crt) { throw "Visual C++ redistributable files were not found" }
foreach ($dll in "msvcp140.dll", "msvcp140_1.dll", "vcruntime140.dll", "vcruntime140_1.dll") {
    Copy-Item (Join-Path $Crt.FullName $dll) $Staging -Force
}

Push-Location (Join-Path $ProjectRoot "desktop")
try {
    npx tauri bundle --bundles nsis --config src-tauri/installer.conf.json
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
} finally {
    Pop-Location
}
Get-ChildItem (Join-Path $Tauri "target\release\bundle\nsis\*-setup.exe") | ForEach-Object {
    Write-Host ("[DONE] {0} ({1:N0} MB)" -f $_.FullName, ($_.Length / 1MB)) -ForegroundColor Green
}
