# This script uses the Actions package token, never the signing key.
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_REPOSITORY -cne 'youmikk/X-Battery' -or $env:GITHUB_REF -cne 'refs/heads/v2' -or
    $env:GITHUB_EVENT_NAME -ne 'push' -or !$env:GHCR_TOKEN) { throw 'Not an authorized publishing run' }
$repo = Split-Path $PSScriptRoot -Parent
$probe = Join-Path $repo 'dist/x-battery.exe'
$registry = 'ghcr.io/youmikk/x-battery-device-pack'
$type = 'application/vnd.x-battery.device-pack.v1+json'
$file = 'rapoo-passive-v1.json'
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
    $path = "$Tag.json"
    & oras blob fetch --registry-config $auth --output $path "$registry@$digest"
    if ($LASTEXITCODE -or "sha256:$((Get-FileHash $path).Hash.ToLowerInvariant())" -cne $digest) { throw "Corrupt layer for $Tag" }
    & $probe pack-verify $path | Out-Host
    if ($LASTEXITCODE) { throw "Invalid signature for $Tag" }
    return (Get-Content -LiteralPath $path -Raw | ConvertFrom-Json)
}
Push-Location (Join-Path $repo 'dist/device-packs')
try {
    $env:GHCR_TOKEN | & oras login --registry-config $auth --username $env:GITHUB_ACTOR --password-stdin ghcr.io
    $env:GHCR_TOKEN = $null
    if ($LASTEXITCODE) { throw 'GHCR login failed' }
    $bundle = Get-Content -Raw -LiteralPath $file | ConvertFrom-Json
    Publish-VerifiedDeviceChannel -Bundle $bundle -ReadRelease ${function:Read-Release} -CheckPrevious {
        param($previous)
        & $probe pack-verify $file --previous "$previous.json" | Out-Host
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
} finally {
    [IO.File]::Delete($auth)
    Pop-Location
}
