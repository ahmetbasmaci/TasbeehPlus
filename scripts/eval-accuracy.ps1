$ErrorActionPreference = "Stop"
$ProjectRoot = Split-Path -Parent $PSScriptRoot
$PythonExe = Join-Path $ProjectRoot "training\.venv\Scripts\python.exe"
$ScriptPath = Join-Path $ProjectRoot "training\benchmark_universal_cpu.py"

if (-not (Test-Path $PythonExe)) {
    throw "Python training environment not found at $PythonExe"
}

& $PythonExe -u $ScriptPath --model "models/fastconformer-ar/model.int8.onnx" --tag "universal_cpu" --max-negs 160
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
