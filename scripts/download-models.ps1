$ErrorActionPreference = "Stop"

$ProjectRoot = Split-Path -Parent $PSScriptRoot
$ConfigPath = Join-Path $ProjectRoot "training\config.json"

if (-not (Test-Path $ConfigPath)) {
    throw "Configuration file not found: $ConfigPath"
}

$Config = Get-Content -Raw -Encoding UTF8 $ConfigPath | ConvertFrom-Json

function Download-IfMissing {
    param(
        [string]$Url,
        [string]$DestinationPath,
        [string]$Label
    )

    $Dir = Split-Path -Parent $DestinationPath
    if (-not (Test-Path $Dir)) {
        New-Item -ItemType Directory -Path $Dir -Force | Out-Null
    }

    if ((Test-Path $DestinationPath) -and ((Get-Item $DestinationPath).Length -gt 1024)) {
        Write-Host "[OK] $Label already exists: $DestinationPath" -ForegroundColor Green
        return
    }

    Write-Host "[Downloading] $Label from $Url ..." -ForegroundColor Cyan
    & curl.exe -fL --retry 3 --retry-delay 2 -o $DestinationPath $Url
    if ($LASTEXITCODE -ne 0) {
        throw "Failed to download $Label from $Url"
    }
    $SizeMB = [math]::Round((Get-Item $DestinationPath).Length / 1MB, 2)
    Write-Host "[OK] Downloaded $Label ($SizeMB MB)" -ForegroundColor Green
}

$VadPath = Join-Path $ProjectRoot $Config.paths.vad_model_path
$SpeakerPath = Join-Path $ProjectRoot $Config.paths.speaker_model_path
$ExportScriptPath = Join-Path $ProjectRoot "training\sherpa_export_onnx_upstream.py"

Download-IfMissing -Url $Config.model_downloads.silero_vad_url -DestinationPath $VadPath -Label "Silero VAD ONNX"
Download-IfMissing -Url $Config.model_downloads.speaker_campp_url -DestinationPath $SpeakerPath -Label "CAM++ Speaker Verification ONNX"
Download-IfMissing -Url $Config.model_downloads.sherpa_whisper_export_script_url -DestinationPath $ExportScriptPath -Label "Sherpa-ONNX Whisper Export Script"
