# Build the UI then the release exe. Usage: powershell -File scripts\build.ps1
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$env:Path += ";$env:USERPROFILE\.cargo\bin"
if (Test-Path "$root\ui\package.json") {
  npm --prefix "$root\ui" ci --no-audit --no-fund; if ($LASTEXITCODE) { throw 'npm ci failed' }
  npm --prefix "$root\ui" run build; if ($LASTEXITCODE) { throw 'ui build failed' }
}
cargo build --release --manifest-path "$root\src-tauri\Cargo.toml"; if ($LASTEXITCODE) { throw 'cargo build failed' }
Write-Host "OK: $root\src-tauri\target\release\claude-taskbar.exe"
