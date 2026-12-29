# Promotion logic shared by the protected publisher and an in-memory test registry.
# ReadRelease must return a verified bundle or $null for a missing tag.
function Publish-VerifiedDeviceChannel {
    param(
        [Parameter(Mandatory)]$Bundle,
        [Parameter(Mandatory)][scriptblock]$ReadRelease,
        [Parameter(Mandatory)][scriptblock]$CheckPrevious,
        [Parameter(Mandatory)][scriptblock]$PushRevision,
        [Parameter(Mandatory)][scriptblock]$Promote
    )
    $channel = 'stable-v2'
    $metadata = [Text.Encoding]::UTF8.GetString([Convert]::FromBase64String($Bundle.manifest)) | ConvertFrom-Json
    $revision = [uint32]$metadata.revision
    if ($revision -le 1) { throw 'The signed r1 baseline is frozen' }
    $tag = "r$revision"
    $stable = & $ReadRelease $channel
    if ($stable -and $stable.manifest -ceq $Bundle.manifest -and $stable.data -ceq $Bundle.data) {
        Write-Host "Already published $tag. Preserving the original signature."
        return
    }
    if (!$stable) {
        # The old channel remains untouched even after all v2 clients upgrade.
        if ($revision -ne 2) { throw 'Missing v2 channel. Only r2 may bootstrap it.' }
        $baseline = & $ReadRelease 'r1'
        if (!$baseline) { throw 'Missing signed baseline' }
        $initial = [Text.Encoding]::UTF8.GetString([Convert]::FromBase64String($baseline.manifest)) | ConvertFrom-Json
        if ($initial.revision -ne 1) { throw 'Unexpected baseline revision' }
        & $CheckPrevious 'r1'
    } else {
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
