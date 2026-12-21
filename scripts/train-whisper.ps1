$ErrorActionPreference = "Stop"
$ProjectRoot = Split-Path -Parent $PSScriptRoot
$PyExe = Join-Path $ProjectRoot "training\.venv\Scripts\python.exe"

if (-not (Test-Path $PyExe)) {
    throw "Python training venv not found at $PyExe"
}

Write-Host "[TRAIN] Fine-tuning local Whisper model on GPU..." -ForegroundColor Cyan
& $PyExe (Join-Path $ProjectRoot "training\train_whisper.py")
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host "[EXPORT] Exporting fine-tuned Whisper model to Sherpa-ONNX INT8 (CPU)..." -ForegroundColor Cyan
& $PyExe (Join-Path $ProjectRoot "training\export_sherpa_onnx.py")
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host "[EXPORT] Exporting GPU-Native FP32 Whisper model for RTX CUDA 12..." -ForegroundColor Cyan
& $PyExe -c @"
import json, subprocess, sys
from pathlib import Path
cfg_path = Path(r'$ProjectRoot\training\config.json')
cfg = json.loads(cfg_path.read_text(encoding='utf-8'))
orig_q, orig_out = cfg['training']['quantize_int8'], cfg['paths']['whisper_output_dir']
cfg['training']['quantize_int8'] = False
cfg['paths']['whisper_output_dir'] = 'models/whisper-gpu'
cfg_path.write_text(json.dumps(cfg, ensure_ascii=False, indent=2), encoding='utf-8')
try:
    subprocess.check_call([sys.executable, r'$ProjectRoot\training\export_sherpa_onnx.py'])
finally:
    cfg['training']['quantize_int8'] = orig_q
    cfg['paths']['whisper_output_dir'] = orig_out
    cfg_path.write_text(json.dumps(cfg, ensure_ascii=False, indent=2), encoding='utf-8')
"@
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
