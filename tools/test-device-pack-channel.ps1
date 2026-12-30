# Offline only. These callbacks never access credentials, ORAS, Git or a network.
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'device-pack-channel.ps1')
function New-MockBundle([uint32]$Revision, [string]$Signature = 'original') {
    $data = @{revision=$Revision} | ConvertTo-Json -Compress
    return @{ manifest=[Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes($data))
              data="models-$Revision"; signature=$Signature }
}
$tags = @{ r1=(New-MockBundle 1); 'stable-v1'=(New-MockBundle 1) }
$log = [Collections.Generic.List[string]]::new()
function Read-MockRelease([string]$Tag) {
    if ($Tag -eq 'stable-v1') { throw 'The old channel is not an input' }
    return $tags[$Tag]
}
function Invoke-MockChannel([uint32]$Number, [switch]$Invalid, [switch]$BadReadback) {
    $log.Clear()
    $inputPack = New-MockBundle $Number 'new'
    Publish-VerifiedDeviceChannel -Bundle $inputPack -ReadRelease ${function:Read-MockRelease} -CheckPrevious {
        param($previous)
        $log.Add("verify $previous")
        if ($Invalid) { throw 'Not cumulative' }
    } -PushRevision {
        param($tag)
        $log.Add("push $tag")
        $tags[$tag] = $inputPack
    } -Promote {
        param($tag, $channel)
        $log.Add("tag $tag $channel")
        $tags[$channel] = if ($BadReadback) { $tags.r1 } else { $tags[$tag] }
    }
}
function Assert-ChannelSteps([string]$Expected) {
    if (($log -join ',') -cne $Expected -or $tags['stable-v1'].data -cne 'models-1') {
        throw "Unexpected channel operations: $log"
    }
}
function Assert-Rejected([scriptblock]$Action, [string]$Message) {
    try { & $Action } catch {
        if ($_.Exception.Message -notlike $Message) { throw }
        return
    }
    throw "Unexpected success: $Message"
}
$ref = 'ghcr.io/youmikk/x-battery-device-pack:stable-v2'
$missing = 'Error response from registry: failed to fetch the content of "{0}": {0}: not found' -f $ref
if (!(Test-DevicePackTagMissing $ref $missing) -or
    !(Test-DevicePackTagMissing $ref 'MANIFEST_UNKNOWN') -or
    !(Test-DevicePackTagMissing $ref 'HTTP 404') -or
    (Test-DevicePackTagMissing $ref 'host not found') -or
    (Test-DevicePackTagMissing $ref 'HTTP 403: denied') -or
    (Test-DevicePackTagMissing $ref ($missing.Replace('stable-v2','r1')))) {
    throw 'Incorrect classification of ORAS manifest fetch error'
}
Assert-Rejected { Invoke-MockChannel 1 } '*frozen*'
if ((Get-NextDevicePackRevision 1 '2026-12-29T16:00:00Z') -ne 2026123001 -or
    (Get-NextDevicePackRevision 2026123001 '2026-12-30T15:59:59Z') -ne 2026123002 -or
    (Get-NextDevicePackRevision 2026123199 '2026-12-31T16:00:00Z') -ne 2027010101) {
    throw 'Unexpected date or batch number'
}
Assert-Rejected { Get-NextDevicePackRevision 2026123099 '2026-12-30T00:00:00Z' } '*daily batches*'
Assert-Rejected { Get-NextDevicePackRevision 2026123101 '2026-12-30T00:00:00Z' } '*Clock*'
foreach ($invalid in 2,2026022901,2026123000) {
    Assert-Rejected { Invoke-MockChannel $invalid } '*dated revision*'
}
Assert-Rejected { Invoke-MockChannel 2026123002 } '*Only the first*'
$tags['r1'] = New-MockBundle 2
Assert-Rejected { Invoke-MockChannel 2026123001 } '*Unexpected baseline*'
$tags['r1'] = New-MockBundle 1
Assert-Rejected { Invoke-MockChannel 2026123001 -Invalid } 'Not cumulative'
Assert-ChannelSteps 'verify r1'
Invoke-MockChannel 2026123001
Assert-ChannelSteps 'verify r1,push r2026123001,tag r2026123001 stable-v2'
Invoke-MockChannel 2026123001
Assert-ChannelSteps ''
$tags['r2026123002'] = New-MockBundle 2026123101
Assert-Rejected { Invoke-MockChannel 2026123002 } '*mismatched*'
Assert-ChannelSteps 'verify stable-v2'
$tags['r2026123002'] = New-MockBundle 2026123002
Invoke-MockChannel 2026123002
Assert-ChannelSteps 'verify stable-v2,tag r2026123002 stable-v2'
if ($tags['stable-v2'].signature -cne 'original') { throw 'Original signed revision replaced' }
Assert-Rejected { Invoke-MockChannel 2026123101 -BadReadback } 'Channel readback failed'
Assert-ChannelSteps 'verify stable-v2,push r2026123101,tag r2026123101 stable-v2'
Write-Host 'Device channel offline tests passed'

# Independent bootstrap, idempotent retries, revision checks and channel isolation.
function New-ExtensionMock([uint32]$Revision) {
    $item=New-MockBundle $Revision
    $raw=@{revision=$Revision;id='x-battery.batteryhub'}|ConvertTo-Json -Compress
    $item.manifest=[Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes($raw))
    return $item
}
function Invoke-ExtensionMock([uint32]$Revision) {
    $item=New-ExtensionMock $Revision
    Publish-VerifiedDeviceChannel -BatteryHub -Bundle $item -ReadRelease ${function:Read-MockRelease} -CheckPrevious {
        param($previous)
        if ($previous -ne 'batteryhub-v1') {throw 'Wrong previous channel'}
        $metadata=[Text.Encoding]::UTF8.GetString([Convert]::FromBase64String($tags[$previous].manifest)) | ConvertFrom-Json
        if ($metadata.revision -ge $Revision) {throw 'Rollback'}
    } -PushRevision {
        param($tag)
        if ($tag -ne "batteryhub-r$Revision") {throw 'Unexpected extension revision'}
        $tags[$tag]=$item
    } -Promote {
        param($tag,$channel)
        if ($channel -ne 'batteryhub-v1') {throw 'Unexpected extension channel'}
        $tags[$channel]=$tags[$tag]
    }
}
$official=$tags['stable-v2']
Invoke-ExtensionMock 2026123101
Invoke-ExtensionMock 2026123101
Invoke-ExtensionMock 2026123102
Assert-Rejected { Invoke-ExtensionMock 2026123101 } 'Rollback'
if ($tags['stable-v2'] -ne $official) {throw 'Official channel was modified'}
Write-Host 'BatteryHub extension channel offline tests passed'
