# Offline only. These callbacks never access credentials, ORAS, Git or a network.
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'device-pack-channel.ps1')
function New-MockBundle([int]$Revision, [string]$Signature = 'original') {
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
function Invoke-MockChannel([int]$Number, [switch]$Invalid, [switch]$BadReadback) {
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
Assert-Rejected { Invoke-MockChannel 1 } '*frozen*'
Assert-Rejected { Invoke-MockChannel 3 } '*Only r2*'
$tags['r1'] = New-MockBundle 2
Assert-Rejected { Invoke-MockChannel 2 } '*Unexpected baseline*'
$tags['r1'] = New-MockBundle 1
Assert-Rejected { Invoke-MockChannel 2 -Invalid } 'Not cumulative'
Assert-ChannelSteps 'verify r1'
Invoke-MockChannel 2
Assert-ChannelSteps 'verify r1,push r2,tag r2 stable-v2'
Invoke-MockChannel 2
Assert-ChannelSteps ''
$tags['r3'] = New-MockBundle 4
Assert-Rejected { Invoke-MockChannel 3 } '*mismatched*'
Assert-ChannelSteps 'verify stable-v2'
$tags['r3'] = New-MockBundle 3
Invoke-MockChannel 3
Assert-ChannelSteps 'verify stable-v2,tag r3 stable-v2'
if ($tags['stable-v2'].signature -cne 'original') { throw 'Original signed revision replaced' }
Assert-Rejected { Invoke-MockChannel 4 -BadReadback } 'Channel readback failed'
Assert-ChannelSteps 'verify stable-v2,push r4,tag r4 stable-v2'
Write-Host 'Device channel offline tests passed'
