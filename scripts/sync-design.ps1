# Copies design sprites + tokens into ui/public (single source stays in design/).
$root = Split-Path -Parent $PSScriptRoot
$pub = Join-Path $root 'ui\public'
New-Item -ItemType Directory -Force (Join-Path $pub 'sprites') | Out-Null
Copy-Item (Join-Path $root 'design\sprites\*.png') (Join-Path $pub 'sprites') -Force
Copy-Item (Join-Path $root 'design\sprites\states.json') (Join-Path $pub 'sprites') -Force
Copy-Item (Join-Path $root 'design\tokens.css') $pub -Force
Write-Host "synced design -> $pub"
New-Item -ItemType Directory -Force (Join-Path $pub 'sprites\acc') | Out-Null
Copy-Item (Join-Path $root 'design\sprites\acc\*.png') (Join-Path $pub 'sprites\acc') -Force
Copy-Item (Join-Path $root 'design\sprites\accessories.json') (Join-Path $pub 'sprites') -Force
foreach ($d in 'ctx', 'tint', 'pant') {
  New-Item -ItemType Directory -Force (Join-Path $pub "sprites\$d") | Out-Null
  Copy-Item (Join-Path $root "design\sprites\$d\*.png") (Join-Path $pub "sprites\$d") -Force
}
Copy-Item (Join-Path $root 'design\sprites\context.json') (Join-Path $pub 'sprites') -Force
