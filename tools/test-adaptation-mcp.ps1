# Exercise the packaged stdio process without accessing user settings or devices.
param([Parameter(Mandatory)][string]$Exe)
$ErrorActionPreference = 'Stop'
$root = Join-Path ([IO.Path]::GetTempPath()) ("xb-mcp-" + [Guid]::NewGuid().ToString('N'))
$dir = [IO.Directory]::CreateDirectory((Join-Path $root 'rog-mouse-ctl'))
$marker = Join-Path $dir.FullName 'mcp-access.txt'
$combo = Join-Path $root 'combo.json'

function Start-AdaptationMcp {
    $info = [Diagnostics.ProcessStartInfo]::new((Resolve-Path -LiteralPath $Exe).Path, 'mcp')
    $info.UseShellExecute = $false
    $info.CreateNoWindow = $true
    $info.RedirectStandardInput = $true
    $info.RedirectStandardOutput = $true
    $info.RedirectStandardError = $true
    $info.EnvironmentVariables['LOCALAPPDATA'] = $root
    return [Diagnostics.Process]::Start($info)
}
function Read-AdaptationReply($Child) {
    $line = $Child.StandardOutput.ReadLineAsync()
    if (!$line.Wait(5000)) { throw 'No MCP reply' }
    return ($line.Result | ConvertFrom-Json)
}
function Assert-AccessDenied($Child) {
    if (!$Child.WaitForExit(5000) -or $Child.ExitCode -eq 0 -or $Child.StandardOutput.ReadToEnd()) {
        throw 'MCP should deny access without a reply'
    }
}

$client = $null
try {
    $sample = Join-Path $PSScriptRoot '../protocols/example-trial.json'
    $result = & $Exe template-replay $sample 'BB B0 00 00 00 01 49' | Out-String
    if ($LASTEXITCODE -or ($result | ConvertFrom-Json).percent -ne 73) { throw 'Integrated replay failed' }
    & $Exe template-export 24AE:1235 $combo | Out-Host
    if ($LASTEXITCODE) { throw 'Passive addition export failed' }
    $single = Get-Content -Raw -LiteralPath $combo | ConvertFrom-Json
    if ($single.devices.Count -ne 1 -or $single.devices[0].pid -ne '1235' -or $single.queries) {
        throw 'Exported unexpected rules'
    }
    $result = & $Exe template-replay $combo 'BB B0 71 60 09 01 09' | Out-String
    if ($LASTEXITCODE -or ($result | ConvertFrom-Json).percent -ne 9) { throw 'Combo receiver replay failed' }
    $client = Start-AdaptationMcp
    Assert-AccessDenied $client
    $client.Dispose()
    [IO.File]::WriteAllText($marker, "inspect_hid:v1`n", [Text.Encoding]::ASCII)
    $client = Start-AdaptationMcp
    $client.StandardInput.WriteLine('{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","clientInfo":{},"capabilities":{}}}')
    if ((Read-AdaptationReply $client).result.serverInfo.name -ne 'x-battery-adapt') { throw 'Initialization failed' }
    $client.StandardInput.WriteLine('{"jsonrpc":"2.0","method":"notifications/initialized"}')
    $client.StandardInput.WriteLine('{"jsonrpc":"2.0","id":2,"method":"tools/list"}')
    $tools = (Read-AdaptationReply $client).result.tools
    if (($tools.name -join ',') -ne 'inspect_hid,lookup_template,replay_battery,query_battery,capture_battery') { throw 'Unexpected tool set' }
    $client.StandardInput.WriteLine('{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"lookup_template","arguments":{"vid":"363C","pid":"ED00"}}}')
    $model = (Read-AdaptationReply $client).result.content[0].text | ConvertFrom-Json
    if ($model.template.path -ne 'protocols/mice/ajazz.json') { throw 'Offline lookup failed' }
    $client.StandardInput.WriteLine('{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"replay_battery","arguments":{"template":{"schema":2,"revision":1,"devices":[{"vid":"248A","name":"Example","pid":"F001","protocol":"gm5se","usages":["0001"],"input_len":9}]},"frame":"09 43 00 00 00 00 00 00 00"}}}')
    $battery = (Read-AdaptationReply $client).result.content[0].text | ConvertFrom-Json
    if ($battery.percent -ne 67) { throw 'Offline replay failed' }
    [IO.File]::WriteAllText($marker, "off`n", [Text.Encoding]::ASCII)
    $client.StandardInput.WriteLine('{"jsonrpc":"2.0","id":3,"method":"ping"}')
    Assert-AccessDenied $client
    Write-Host 'MCP default denial, handshake, tool list, offline lookup, replay and revocation passed'
} finally {
    if ($client) {
        if (!$client.HasExited) { $client.StandardInput.Close() }
        $client.Dispose()
    }
    [IO.File]::Delete($marker)
    [IO.File]::Delete($combo)
    [IO.Directory]::Delete($dir.FullName)
    [IO.Directory]::Delete($root)
}
