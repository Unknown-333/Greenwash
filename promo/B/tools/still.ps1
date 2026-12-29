param([string]$shot, [int]$frame = 90, [string]$out = "", [string]$comp = "Frame")
if ($out -eq "") { $out = "stills/$shot.png" }
Set-Location (Split-Path $PSScriptRoot)
$props = '{\"shot\":\"' + $shot + '\"}'
npx remotion still src/index.ts $comp $out --gl=angle --frame=$frame --props=$props --log=error 2>&1 | Select-Object -Last 5
