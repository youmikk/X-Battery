# Only update the local release marker. Signing and publishing require a v2 push.
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'device-pack-channel.ps1')
$path = Join-Path (Split-Path $PSScriptRoot -Parent) 'protocols/channel-v1.json'
$current = Get-Content -Raw -LiteralPath $path | ConvertFrom-Json
if (!$current.revision) { throw 'Missing current revision' }
$next = Get-NextDevicePackRevision -Previous $current.revision
$json = @{revision=$next} | ConvertTo-Json -Compress
[IO.File]::WriteAllText($path, "$json`n", [Text.UTF8Encoding]::new($false))
Write-Host "Prepared device pack r$next"
