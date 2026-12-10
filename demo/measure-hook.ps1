param(
  [string]$Exe = (Join-Path $PSScriptRoot '..\src-tauri\target\release\claude-taskbar.exe'),
  [int]$Runs = 20
)
# Wall time of `claude-taskbar.exe --hook` with a piped SessionStart payload, app closed.
# Case "no endpoint": endpoint.json missing. Case "dead pid": endpoint.json names a process that is gone.
$payload = '{"hook_event_name":"SessionStart","session_id":"t","cwd":"C:/x"}'
$tmp = Join-Path $env:TEMP "ct-measure-$PID"
New-Item -ItemType Directory -Force $tmp | Out-Null
$env:CLAUDE_TASKBAR_DIR = $tmp

function Measure-Once {
  $psi = New-Object Diagnostics.ProcessStartInfo $Exe, '--hook'
  $psi.UseShellExecute = $false; $psi.RedirectStandardInput = $true
  $psi.RedirectStandardOutput = $true; $psi.RedirectStandardError = $true; $psi.CreateNoWindow = $true
  $sw = [Diagnostics.Stopwatch]::StartNew()
  $p = [Diagnostics.Process]::Start($psi)
  $p.StandardInput.Write($payload); $p.StandardInput.Close()
  $p.WaitForExit()
  $sw.Stop()
  [pscustomobject]@{ Ms = $sw.Elapsed.TotalMilliseconds; Exit = $p.ExitCode; Out = $p.StandardOutput.ReadToEnd().Length + $p.StandardError.ReadToEnd().Length }
}

foreach ($case in 'no endpoint', 'dead pid') {
  Remove-Item "$tmp\endpoint.json" -ErrorAction SilentlyContinue
  if ($case -eq 'dead pid') {
    '{"port":47800,"token":"9f2c1a7e5b3d48f0a6c2e19b7d405e83","pid":4000000,"version":"0"}' | Set-Content "$tmp\endpoint.json"
  }
  Measure-Once | Out-Null   # warm the file cache
  $r = 1..$Runs | ForEach-Object { Measure-Once }
  $s = $r.Ms | Sort-Object
  '{0}: runs={1} median={2:N1} ms p95={3:N1} ms max={4:N1} ms nonzero-exit={5} bytes-printed={6}' -f $case, $Runs,
    $s[[int]($Runs / 2)], $s[[math]::Ceiling($Runs * 0.95) - 1], $s[-1],
    @($r | Where-Object Exit -ne 0).Count, ($r | Measure-Object Out -Sum).Sum
}
Remove-Item -Recurse -Force $tmp
