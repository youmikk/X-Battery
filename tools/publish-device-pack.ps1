# This script uses the Actions package token, never the signing key.
param([switch]$BatteryHub)
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_REPOSITORY -cne 'youmikk/X-Battery' -or $env:GITHUB_REF -cne 'refs/heads/v2' -or
    $env:GITHUB_EVENT_NAME -ne 'push' -or !$env:GHCR_TOKEN) { throw 'Not an authorized publishing run' }
$repo = Split-Path $PSScriptRoot -Parent
$probe = Join-Path $repo 'dist/x-battery.exe'
$registry = 'ghcr.io/youmikk/x-battery-device-pack'
$type = 'application/vnd.x-battery.device-pack.v1+json'
$file = if ($BatteryHub) { 'batteryhub-v1.json' } else { 'rapoo-passive-v1.json' }
$operation = if ($BatteryHub) { 'pack-batteryhub-verify' } else { 'pack-verify' }
. (Join-Path $PSScriptRoot 'device-pack-channel.ps1')
$auth = Join-Path $env:RUNNER_TEMP ('oras-' + [guid]::NewGuid().ToString('N') + '.json')
function Read-Release([string]$Tag) {
    $lines = & oras manifest fetch --registry-config $auth "${registry}:$Tag" 2>&1
    if ($LASTEXITCODE) {
        if (Test-DevicePackTagMissing "${registry}:$Tag" ($lines -join ' ')) { return $null }
        throw "Cannot inspect tag $Tag. $lines"
    }
    $manifest = ($lines -join '') | ConvertFrom-Json
    if ($manifest.schemaVersion -ne 2 -or $manifest.artifactType -cne $type -or
        $manifest.layers.Count -ne 1 -or $manifest.layers[0].mediaType -cne $type -or
        $manifest.layers[0].size -lt 1 -or $manifest.layers[0].size -gt 1536KB -or
        $manifest.layers[0].digest -cnotmatch '^sha256:[0-9a-f]{64}$') {
        throw "Unexpected artifact at $Tag"
    }
    $digest = $manifest.layers[0].digest
    $path = "readback-$Tag.json"
    if (Test-Path -LiteralPath $path) { [IO.File]::Delete((Join-Path (Get-Location) $path)) }
    & oras blob fetch --registry-config $auth --output $path "$registry@$digest"
    if ($LASTEXITCODE -or "sha256:$((Get-FileHash $path).Hash.ToLowerInvariant())" -cne $digest) { throw "Corrupt layer for $Tag" }
    & $probe $operation $path | Out-Host
    if ($LASTEXITCODE) { throw "Invalid signature for $Tag" }
    return (Get-Content -LiteralPath $path -Raw | ConvertFrom-Json)
}
Push-Location (Join-Path $repo 'dist/device-packs')
try {
    $env:GHCR_TOKEN | & oras login --registry-config $auth --username $env:GITHUB_ACTOR --password-stdin ghcr.io
    $env:GHCR_TOKEN = $null
    if ($LASTEXITCODE) { throw 'GHCR login failed' }
    $bundle = Get-Content -Raw -LiteralPath $file | ConvertFrom-Json
    Publish-VerifiedDeviceChannel -BatteryHub:$BatteryHub -Bundle $bundle -ReadRelease ${function:Read-Release} -CheckPrevious {
        param($previous)
        & $probe $operation $file --previous "readback-$previous.json" | Out-Host
        if ($LASTEXITCODE) { throw 'Update must be cumulative and newer' }
    } -PushRevision {
        param($tag)
        & oras push --registry-config $auth --image-spec v1.1 --artifact-type $type --annotation 'org.opencontainers.image.source=https://github.com/youmikk/X-Battery' --annotation "org.opencontainers.image.version=$tag" "${registry}:$tag" "${file}:$type"
        if ($LASTEXITCODE) { throw 'Version push failed' }
    } -Promote {
        param($tag, $channel)
        & oras tag --registry-config $auth "${registry}:$tag" $channel
        if ($LASTEXITCODE) { throw 'Channel promotion failed' }
    }
    # Mirror the exact signed registry bytes. A repeated run may have
    # generated a different signature over an identical manifest.
    foreach ($name in @('stable-v2','batteryhub-v1')) {
        $operation = if ($name -eq 'batteryhub-v1') { 'pack-batteryhub-verify' } else { 'pack-verify' }
        if (Read-Release $name) {
            Copy-Item -LiteralPath "readback-$name.json" -Destination "../$name.json" -Force
        } elseif ($BatteryHub -or $name -eq 'stable-v2') { throw "Missing published tag $name" }
    }
} finally {
    [IO.File]::Delete($auth)
    Pop-Location
}
