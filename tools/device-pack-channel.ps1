# Use the same calendar day on developer machines and on UTC Actions runners.
function Get-NextDevicePackRevision {
    param([uint32]$Previous, [datetimeoffset]$Now = [datetimeoffset]::UtcNow)
    $day = $Now.ToOffset([timespan]::FromHours(8)).ToString('yyyyMMdd', [cultureinfo]::InvariantCulture)
    $first = [uint32]($day + '01')
    if ($Previous -lt $first) { return $first }
    if ($Previous -ge $first + 98) { throw 'Clock moved backwards or all daily batches are used' }
    return [uint32]($Previous + 1)
}

# ORAS 1.3 also emits a reference-qualified "not found" without an HTTP code.
# Only the requested tag may be absent. Fail closed on permission/network errors.
function Test-DevicePackTagMissing([string]$Reference, [string]$Message) {
    $suffix = [regex]::Escape($Reference) + ': not found\s*$'
    return ($Message -match 'manifest[_ ]unknown|\b404\b' -or $Message -cmatch $suffix)
}

# Promotion logic shared by the protected publisher and an in-memory test registry.
# ReadRelease must return a verified bundle or $null for a missing tag.
function Publish-VerifiedDeviceChannel {
    param(
        [switch]$BatteryHub,
        [Parameter(Mandatory)]$Bundle,
        [Parameter(Mandatory)][scriptblock]$ReadRelease,
        [Parameter(Mandatory)][scriptblock]$CheckPrevious,
        [Parameter(Mandatory)][scriptblock]$PushRevision,
        [Parameter(Mandatory)][scriptblock]$Promote
    )
    $channel = if ($BatteryHub) { 'batteryhub-v1' } else { 'stable-v2' }
    $metadata = [Text.Encoding]::UTF8.GetString([Convert]::FromBase64String($Bundle.manifest)) | ConvertFrom-Json
    $revision = [uint32]$metadata.revision
    if ($revision -le 1) { throw 'The signed r1 baseline is frozen' }
    $stamp = $revision.ToString([cultureinfo]::InvariantCulture)
    $date = [datetime]::MinValue
    if ($stamp.Length -ne 10 -or $stamp.EndsWith('00') -or
        ![datetime]::TryParseExact($stamp.Substring(0,8), 'yyyyMMdd', [cultureinfo]::InvariantCulture,
                                   [Globalization.DateTimeStyles]::None, [ref]$date)) {
        throw 'Expected a dated revision in yyyyMMddNN format (01-99)'
    }
    if ($BatteryHub -and $metadata.id -cne 'x-battery.batteryhub') { throw 'Wrong extension ID' }
    if (!$BatteryHub -and $metadata.id -ceq 'x-battery.batteryhub') { throw 'Wrong official ID' }
    $tag = if ($BatteryHub) { "batteryhub-r$revision" } else { "r$revision" }
    $stable = & $ReadRelease $channel
    if ($stable -and $stable.manifest -ceq $Bundle.manifest -and $stable.data -ceq $Bundle.data) {
        Write-Host "Already published $tag. Preserving the original signature."
        return
    }
    if (!$stable -and !$BatteryHub) {
        # The old channel remains untouched even after all v2 clients upgrade.
        if ($revision -ne 2026123001) { throw 'Missing v2 channel. Only the first dated pack may bootstrap it.' }
        $baseline = & $ReadRelease 'r1'
        if (!$baseline) { throw 'Missing signed baseline' }
        $initial = [Text.Encoding]::UTF8.GetString([Convert]::FromBase64String($baseline.manifest)) | ConvertFrom-Json
        if ($initial.revision -ne 1) { throw 'Unexpected baseline revision' }
        & $CheckPrevious 'r1'
    } elseif ($stable) {
        & $CheckPrevious $channel
    }
    $existing = & $ReadRelease $tag
    if (!$existing) {
        & $PushRevision $tag
        $existing = & $ReadRelease $tag
    }
    if (!$existing -or $existing.manifest -cne $Bundle.manifest -or $existing.data -cne $Bundle.data) {
        throw "Refusing to promote mismatched $tag"
    }
    & $Promote $tag $channel
    $published = & $ReadRelease $channel
    if (!$published -or $published.signature -cne $existing.signature -or
        $published.manifest -cne $existing.manifest -or $published.data -cne $existing.data) {
        throw 'Channel readback failed'
    }
    Write-Host "Verified $tag and $channel"
}
