# Gives the next release its number everywhere at once: scripts\set-version.ps1 2.1.0
# The release steps are in README.md.
param([Parameter(Mandatory)][ValidatePattern('^\d+\.\d+\.\d+$')][string]$Version)
$ErrorActionPreference = "Stop"
$Desktop = Join-Path (Split-Path -Parent $PSScriptRoot) "desktop"
$Current = (Get-Content (Join-Path $Desktop "src-tauri\tauri.conf.json") -Raw | ConvertFrom-Json).version
if ([version]$Version -le [version]$Current) { throw "$Version is not newer than $Current" }

$Old = [regex]::Escape($Current)
$Places = [ordered]@{
    "package.json"              = "(?m)^(  `"version`": `")$Old"
    "src-tauri\tauri.conf.json" = "(?m)^(\s*`"version`": `")$Old"
    "src-tauri\Cargo.toml"      = "(?m)^(version = `")$Old"
    "src-tauri\Cargo.lock"      = "(name = `"tasbeehplus-desktop`"\r?\nversion = `")$Old"
}
# Everything is checked before anything is written, so the numbers can never differ.
$Changed = [ordered]@{}
foreach ($place in $Places.GetEnumerator()) {
    $path = Join-Path $Desktop $place.Key
    $text = [IO.File]::ReadAllText($path)
    if ([regex]::Matches($text, $place.Value).Count -ne 1) { throw "Version $Current was not found once in $path" }
    $Changed[$path] = [regex]::Replace($text, $place.Value, "`${1}$Version")
}
foreach ($file in $Changed.GetEnumerator()) { [IO.File]::WriteAllText($file.Key, $file.Value) }
Write-Host "[DONE] $Current -> $Version" -ForegroundColor Green
