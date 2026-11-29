param(
  [string]$NodeAddress = '192.168.1.162',
  [int]$Port = 7436
)

$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$meshctl = Join-Path (Split-Path -Parent $repo) 'meshctl'
$meshctld = Join-Path $meshctl 'target\debug\meshctld.exe'
$mcp = Join-Path $repo 'target\debug\mesh-agent-mcp.exe'
$data = Join-Path $env:TEMP ('mesh-agent-mcp-live-' + [guid]::NewGuid().ToString('N'))

function Wait-Http([string]$uri) {
  for ($i = 0; $i -lt 30; $i++) {
    try { return Invoke-RestMethod -Uri $uri -TimeoutSec 2 } catch { Start-Sleep -Milliseconds 500 }
  }
  throw "Timed out waiting for $uri"
}

function Invoke-Mcp([System.Diagnostics.Process]$process, [int]$id, [string]$name, [hashtable]$arguments) {
  $request = @{ jsonrpc = '2.0'; id = $id; method = 'tools/call'; params = @{ name = $name; arguments = $arguments } } | ConvertTo-Json -Compress
  $process.StandardInput.WriteLine($request)
  $process.StandardInput.Flush()
  do { $line = $process.StandardOutput.ReadLine() } while ($line -and $line -notmatch '"id":' + $id)
  if (-not $line) { throw "MCP returned no response for $name" }
  return $line | ConvertFrom-Json
}

$daemon = Start-Process -FilePath $meshctld -ArgumentList '--data', $data, '--listen', "127.0.0.1:$Port" -WindowStyle Hidden -PassThru
$mcpProcess = $null
try {
  $base = "http://127.0.0.1:$Port"
  Wait-Http "$base/api/v1/version" | Out-Null
  $body = @{ name = "test-node-$NodeAddress"; kind = 'meshtastic'; address = $NodeAddress; enabled = $true } | ConvertTo-Json -Compress
  Invoke-RestMethod -Method Post -Uri "$base/api/v1/radios" -ContentType 'application/json' -Body $body | Out-Null
  for ($i = 0; $i -lt 30; $i++) {
    $status = Invoke-RestMethod -Uri "$base/api/v1/radios/1/status"
    if ($status.link -eq 'ready') { break }
    Start-Sleep -Seconds 1
  }
  Write-Output ('RADIO_STATUS=' + ($status | ConvertTo-Json -Depth 8 -Compress))

  $psi = [System.Diagnostics.ProcessStartInfo]::new()
  $psi.FileName = $mcp
  $psi.Arguments = "--url $base --allow-write"
  $psi.UseShellExecute = $false
  $psi.RedirectStandardInput = $true
  $psi.RedirectStandardOutput = $true
  $psi.CreateNoWindow = $true
  $mcpProcess = [System.Diagnostics.Process]::Start($psi)
  $init = @{ jsonrpc = '2.0'; id = 1; method = 'initialize'; params = @{} } | ConvertTo-Json -Compress
  $mcpProcess.StandardInput.WriteLine($init); $mcpProcess.StandardInput.Flush(); $null = $mcpProcess.StandardOutput.ReadLine()

  $channelsResponse = Invoke-Mcp $mcpProcess 2 'list_channels' @{ radio = 1 }
  $channels = $channelsResponse.result.structuredContent
  Write-Output ('CHANNEL_RESPONSE=' + ($channelsResponse | ConvertTo-Json -Depth 8 -Compress))
  Write-Output ('CHANNELS=' + ($channels | ConvertTo-Json -Depth 8 -Compress))
  $test = @($channels | Where-Object { $_.name -and $_.name -match '(?i)test' }) | Select-Object -First 1
  if (-not $test) { throw 'No channel with "test" in its name was found; no message was sent.' }
  $channel = [int]$test.index
  $message = "mesh-agent-mcp live write test $(Get-Date -Format o)"
  $send = Invoke-Mcp $mcpProcess 3 'send_text' @{ radio = 1; channel = $channel; text = $message }
  $send | ConvertTo-Json -Depth 8
  Write-Output "SENT channel=$channel message=$message"
}
finally {
  if ($mcpProcess) { if (-not $mcpProcess.HasExited) { $mcpProcess.Kill() }; $mcpProcess.Dispose() }
  if ($daemon) { if (-not $daemon.HasExited) { $daemon.Kill() }; $daemon.Dispose() }
}
