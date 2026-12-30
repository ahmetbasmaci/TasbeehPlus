# Stages and packs a Microsoft Store MSIX package using Windows SDK makeappx.exe.
# Requires running scripts\build-app.ps1 first.
$ErrorActionPreference = "Stop"
$ProjectRoot = Split-Path -Parent $PSScriptRoot
$ExePath = Join-Path $ProjectRoot "desktop\src-tauri\target\release\tasbeehplus-desktop.exe"
if (-not (Test-Path $ExePath)) {
    throw "Build the release app first: scripts\build-app.ps1"
}

$OutDir = Join-Path $ProjectRoot "desktop\src-tauri\target\msix-stage"
$AssetsDir = Join-Path $OutDir "Assets"
if (Test-Path $OutDir) { Remove-Item $OutDir -Recurse -Force }
New-Item -ItemType Directory -Force $AssetsDir | Out-Null

Copy-Item $ExePath $OutDir -Force

# Sherpa / ONNX Runtime CPU DLLs
$Sherpa = Join-Path $ProjectRoot "models\sherpa-cpu\sherpa-onnx-v2.0.4-win-x64-shared-MD-Release-no-tts-lib\lib"
foreach ($dll in "onnxruntime.dll", "onnxruntime_providers_shared.dll", "sherpa-onnx-c-api.dll") {
    Copy-Item (Join-Path $Sherpa $dll) $OutDir -Force
}

# Visual C++ Runtime DLLs (so the MSIX runs on clean Windows PCs without VS installed)
$Crt = Get-ChildItem "$env:ProgramFiles\Microsoft Visual Studio\*\*\VC\Redist\MSVC\*\x64\Microsoft.VC*.CRT" -Directory -ErrorAction SilentlyContinue |
    Sort-Object FullName | Select-Object -Last 1
if (-not $Crt) {
    $Crt = Get-ChildItem "${env:ProgramFiles(x86)}\Microsoft Visual Studio\*\*\VC\Redist\MSVC\*\x64\Microsoft.VC*.CRT" -Directory -ErrorAction SilentlyContinue |
        Sort-Object FullName | Select-Object -Last 1
}
if ($Crt) {
    foreach ($dll in "msvcp140.dll", "msvcp140_1.dll", "vcruntime140.dll", "vcruntime140_1.dll") {
        $srcDll = Join-Path $Crt.FullName $dll
        if (Test-Path $srcDll) { Copy-Item $srcDll $OutDir -Force }
    }
}

# Offline AI models
$ModelsOut = Join-Path $OutDir "models"
New-Item -ItemType Directory -Force $ModelsOut | Out-Null
foreach ($rel in @(
    "fastconformer-ar\model.int8.onnx",
    "fastconformer-ar\tokens.txt",
    "fastconformer-ar\fbank_mel_80.bin",
    "vad\ten-vad.onnx",
    "vad\silero_vad.onnx",
    "denoiser\gtcrn_simple.onnx",
    "speaker\redimnet2_b3.onnx",
    "speaker\imposter_cohort.bin"
)) {
    $src = Join-Path (Join-Path $ProjectRoot "models") $rel
    $dst = Join-Path $ModelsOut $rel
    New-Item -ItemType Directory -Force (Split-Path -Parent $dst) | Out-Null
    Copy-Item $src $dst -Force
}

# Resize Store visual assets to exact MSIX manifest dimensions
Add-Type -AssemblyName System.Drawing
$IconPath = Join-Path $ProjectRoot "desktop\src-tauri\icons\icon.png"
$srcImg = [System.Drawing.Image]::FromFile($IconPath)
try {
    $sizes = @{
        "StoreLogo.png"          = 50
        "Square150x150Logo.png"  = 150
        "Square44x44Logo.png"    = 44
    }
    foreach ($entry in $sizes.GetEnumerator()) {
        $dim = [int]$entry.Value
        $bmp = New-Object System.Drawing.Bitmap($dim, $dim)
        try {
            $g = [System.Drawing.Graphics]::FromImage($bmp)
            try {
                $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
                $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::HighQuality
                $g.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
                $g.DrawImage($srcImg, 0, 0, $dim, $dim)
            } finally {
                $g.Dispose()
            }
            $bmp.Save((Join-Path $AssetsDir $entry.Key), [System.Drawing.Imaging.ImageFormat]::Png)
        } finally {
            $bmp.Dispose()
        }
    }
} finally {
    $srcImg.Dispose()
}

$Version = (Get-Content (Join-Path $ProjectRoot "desktop\src-tauri\tauri.conf.json") -Raw | ConvertFrom-Json).version
$MsixVersion = "$Version.0"
$ManifestSrc = Join-Path $ProjectRoot "store\AppxManifest.template.xml"
$ManifestText = (Get-Content $ManifestSrc -Raw) -creplace 'Version="[^"]+"', "Version=`"$MsixVersion`""
[IO.File]::WriteAllText((Join-Path $OutDir "AppxManifest.xml"), $ManifestText)

$MakeAppx = Get-ChildItem -Path "${env:ProgramFiles(x86)}\Windows Kits\10\bin" -Filter "makeappx.exe" -Recurse -ErrorAction SilentlyContinue |
    Where-Object { $_.FullName -match "\\x64\\makeappx\.exe$" } |
    Sort-Object FullName | Select-Object -Last 1

if ($MakeAppx) {
    $MsixOut = Join-Path $ProjectRoot "desktop\src-tauri\target\TasbeehPlus_${MsixVersion}_x64.msix"
    if (Test-Path $MsixOut) { Remove-Item $MsixOut -Force }
    & $MakeAppx.FullName pack /o /d $OutDir /p $MsixOut
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    $sizeMb = (Get-Item $MsixOut).Length / 1MB
    Write-Host ("[DONE] Packed MSIX ready for Microsoft Store: {0} ({1:N1} MB)" -f $MsixOut, $sizeMb) -ForegroundColor Green
} else {
    Write-Host "[DONE] MSIX staging folder ready at: $OutDir" -ForegroundColor Green
    Write-Host "[NEXT] Install Windows 10/11 SDK and run: makeappx.exe pack /d `"$OutDir`" /p TasbeehPlus.msix" -ForegroundColor Cyan
}
