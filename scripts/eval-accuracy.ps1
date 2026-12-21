$ErrorActionPreference = "Stop"
$ProjectRoot = Split-Path -Parent $PSScriptRoot
$PythonExe = Join-Path $ProjectRoot "training\.venv\Scripts\python.exe"
$ScriptPath = Join-Path $ProjectRoot "training\eval_accuracy.py"

if (-not (Test-Path $PythonExe)) {
    throw "Python training environment not found at $PythonExe"
}

& $PythonExe -u $ScriptPath --bluetooth --extra-negatives 150
if ($LASTEXITCODE -ne 0) {
    exit $LASTEXITCODE
}
