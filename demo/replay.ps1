<#
.SYNOPSIS
  Replays recorded Claude Code hook events into the running widget.
.EXAMPLE
  powershell -File demo\replay.ps1 demo\fixtures\basic.jsonl
  powershell -File demo\replay.ps1 demo\fixtures\basic.jsonl -Speed 4
Each line of the file is { "delayMs": 400, "event": { ...hook JSON... } }.
Set CLAUDE_TASKBAR_DIR to read endpoint.json from somewhere other than %APPDATA%\claude-taskbar.
#>
param(
  [Parameter(Mandatory = $true, Position = 0)][string]$File,
  [double]$Speed = 1
)
$ErrorActionPreference = 'Stop'
$dir = if ($env:CLAUDE_TASKBAR_DIR) { $env:CLAUDE_TASKBAR_DIR } else { Join-Path $env:APPDATA 'claude-taskbar' }
$ep = Get-Content -Raw (Join-Path $dir 'endpoint.json') | ConvertFrom-Json
$url = "http://127.0.0.1:$($ep.port)/h/$($ep.token)"

foreach ($line in Get-Content $File) {
  if (-not $line.Trim()) { continue }
  $step = $line | ConvertFrom-Json
  if ($step.delayMs -gt 0) { Start-Sleep -Milliseconds ([int]($step.delayMs / $Speed)) }
  $body = $step.event | ConvertTo-Json -Depth 10 -Compress
  $r = Invoke-WebRequest -Uri $url -Method Post -Body ([Text.Encoding]::UTF8.GetBytes($body)) `
        -ContentType 'application/json' -UseBasicParsing
  '{0,-18} {1} -> {2}' -f $step.event.hook_event_name, $step.event.session_id, $r.StatusCode
}
