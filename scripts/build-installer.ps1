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

# Installed copies accept an update only if it is signed with this key. It must never enter the repository,
# and without it they can no longer be updated: keep a backup.
$Key = Join-Path $env:USERPROFILE ".tauri\tasbeehplus.key"
if (-not (Test-Path $Key)) { throw "The signing key is missing: $Key. Restore it from the backup." }
$env:TAURI_SIGNING_PRIVATE_KEY = $Key
$env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = ""

Push-Location (Join-Path $ProjectRoot "desktop")
try {
    pnpm exec tauri bundle --bundles nsis --config src-tauri/installer.conf.json
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
} finally {
    Pop-Location
}
# Every release carries this same file name: the site's download button asks GitHub for it in the latest release.
$Version = (Get-Content (Join-Path $Tauri "tauri.conf.json") -Raw | ConvertFrom-Json).version
$Nsis = Join-Path $Tauri "target\release\bundle\nsis"
$Setup = Join-Path $Nsis "TasbeehPlus-setup.exe"
$Built = Join-Path $Nsis "TasbeehPlus_${Version}_x64-setup.exe"
Copy-Item $Built $Setup -Force
# Installed copies read this file from the latest release to learn about a newer version.
$Manifest = [ordered]@{
    version   = $Version
    pub_date  = (Get-Date).ToUniversalTime().ToString("yyyy-MM-ddTHH:mm:ssZ")
    platforms = @{ "windows-x86_64" = [ordered]@{
        signature = [IO.File]::ReadAllText("$Built.sig").Trim()
        url       = "https://github.com/ahmetbasmaci/TasbeehPlus/releases/download/v$Version/TasbeehPlus-setup.exe"
    } }
}
[IO.File]::WriteAllText((Join-Path $Nsis "latest.json"), ($Manifest | ConvertTo-Json -Depth 5))
Write-Host ("[DONE] v{0}: {1} ({2:N0} MB)" -f $Version, $Setup, ((Get-Item $Setup).Length / 1MB)) -ForegroundColor Green
