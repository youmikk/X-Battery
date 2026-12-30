# PowerShell 7 on Windows. This tool never publishes files.
[CmdletBinding(DefaultParameterSetName='Sign')]
param(
    [Parameter(Mandatory, ParameterSetName='Init')][switch]$Initialize,
    [Parameter(Mandatory, ParameterSetName='Fixtures')][switch]$TestFixtures,
    [Parameter(Mandatory, ParameterSetName='Sign')][string]$Source,
    [Parameter(Mandatory, ParameterSetName='Sign')][string]$Minimum,
    [Parameter(Mandatory, ParameterSetName='Sign')][string]$Before,
    [Parameter(ParameterSetName='Sign')][switch]$ActionsKey,
    [Parameter(ParameterSetName='Sign')][switch]$BatteryHub,
    [Parameter(Mandatory,ParameterSetName='HubFixtures')][switch]$HubFixtures
)
$ErrorActionPreference = 'Stop'
$repo = Split-Path $PSScriptRoot -Parent
$public = Join-Path $repo 'protocols/device-pack-public.txt'
$secret = Join-Path $env:LOCALAPPDATA 'X-Battery-Signing/device-pack-v1.dpapi'
$utf8 = [Text.UTF8Encoding]::new($false, $true)
function New-SignedBundle($Signer, [byte[]]$Bytes, $Min, $Max) {
    if ($Bytes.Length -gt 1MB) { throw 'Payload exceeds 1 MiB' }
    $data = $utf8.GetString($Bytes) | ConvertFrom-Json
    if (($data.devices.Count + $data.queries.Count) -gt 4096) { throw 'Too many device records' }
    $manifest = [ordered]@{
        id=$(if ($BatteryHub -or $HubFixtures) {'x-battery.batteryhub'} else {'x-battery.rapoo-passive'}); schema=1; revision=$data.revision
        min_app=$Min; before_app=$Max; bytes=$Bytes.Length
        sha256=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($Bytes)).ToLowerInvariant()
    }
    $raw = $utf8.GetBytes(($manifest | ConvertTo-Json -Compress))
    $sig = $Signer.SignData($raw, [Security.Cryptography.HashAlgorithmName]::SHA256,
        [Security.Cryptography.DSASignatureFormat]::IeeeP1363FixedFieldConcatenation)
    return ([ordered]@{
        manifest=[Convert]::ToBase64String($raw)
        signature=[Convert]::ToBase64String($sig)
        data=[Convert]::ToBase64String($Bytes)
    } | ConvertTo-Json -Compress)
}

$signer = [Security.Cryptography.ECDsaCng]::new(256)
try {
    if ($HubFixtures) {
        $pub = $signer.Key.Export([Security.Cryptography.CngKeyBlobFormat]::EccPublicBlob)
        $signed = foreach ($number in 2,3) {
            $row = [ordered]@{id='03F0:FA00';profile='bh-raigor-03f0';name='Example only'}
            $rows = @($row)
            if ($number -eq 3) { $rows += [ordered]@{id='03F0:FA01';profile='bh-raigor-03f0';name='New model'} }
            $data = [ordered]@{schema=1;revision=$number;devices=$rows} | ConvertTo-Json -Compress -Depth 5
            New-SignedBundle $signer $utf8.GetBytes($data) '2.0.0' '3.0.0' | ConvertFrom-Json
        }
        $fixture = [ordered]@{public=[Convert]::ToBase64String($pub);bundles=$signed}
        [IO.File]::WriteAllText("$repo/protocols/fixtures/batteryhub.json", ($fixture | ConvertTo-Json -Depth 5), $utf8)
        return
    }
    if ($TestFixtures) {
        # Generate a disposable test identity. Never sign synthetic devices with the release key.
        $dir = Join-Path $repo 'protocols/fixtures'
        [void][IO.Directory]::CreateDirectory($dir)
        $pub = $signer.Key.Export([Security.Cryptography.CngKeyBlobFormat]::EccPublicBlob)
        [IO.File]::WriteAllText("$dir/public.txt", [Convert]::ToBase64String($pub), $utf8)
        foreach ($n in 1,2,3,4,5,6,7) {
            $pidText = if ($n -eq 4) { '185A' } else { 'F001' }
            $devices = @([ordered]@{name='Example';pid=$pidText;protocol='vt9';usages=@('0002');input_len=7})
            if ($n -eq 1) { $devices = @() }
            if ($n -eq 3) { $devices += [ordered]@{name='Keyboard';pid='F002';protocol='v700';usages=@('000E');input_len=9} }
            if ($n -eq 7) { $devices[0].input_len=32 }
            $json = [ordered]@{schema=1;revision=$n;vid='24AE';devices=$devices} | ConvertTo-Json -Compress -Depth 5
            $min = if ($n -eq 5) { '99.0.0' } else { '1.6.0' }
            $max = if ($n -eq 6) { '1.6.0' } else { '100.0.0' }
            $bundle = New-SignedBundle $signer $utf8.GetBytes($json) $min $max
            [IO.File]::WriteAllText("$dir/$n.json", $bundle, $utf8)
        }
        # Store only the recipe and signature, not a megabyte of repeated test records.
        $row = '{"profile":"ajazz-hechi-363c","vid":"363C","pid":"8000","name":"Example only","product":"Example Mouse","page":"FFA0","usage":"0002","mi":2,"input_len":64,"output_len":64,"feature_len":0}'
        $prefix = '{"schema":3,"revision":2,"devices":[],"queries":['
        $rows = foreach ($id in 0x8000..0x8fff) { $row.Replace('8000', $id.ToString('X4')) }
        $payload = ($prefix + ($rows -join ',') + ']}').PadRight(1MB)
        $large = New-SignedBundle $signer $utf8.GetBytes($payload) '1.6.0' '3.0.0' | ConvertFrom-Json
        $recipe = [ordered]@{
            public=[Convert]::ToBase64String($pub); prefix=$prefix; row=$row
            manifest=$large.manifest; signature=$large.signature
        }
        [IO.File]::WriteAllText("$dir/capacity.json", ($recipe | ConvertTo-Json), $utf8)
        # Public receiver evidence, disposable signer. Do not use the distribution key.
        $brand = Get-Content -Raw -LiteralPath (Join-Path $repo 'protocols/mice/rapoo.json') | ConvertFrom-Json
        $candidate = @($brand.updates.devices | Where-Object { $_.vid -eq '24AE' -and $_.pid -eq '1235' })
        if ($candidate.Count -ne 1) { throw 'Expected one Rapoo combo mouse rule' }
        $sourceData = [ordered]@{schema=2;revision=2;devices=$candidate} | ConvertTo-Json -Compress -Depth 6
        $sample = New-SignedBundle $signer $utf8.GetBytes($sourceData) '1.6.0' '3.0.0' | ConvertFrom-Json
        $fixture = [ordered]@{public=[Convert]::ToBase64String($pub);bundle=$sample}
        [IO.File]::WriteAllText("$dir/rapoo-1235.json", ($fixture | ConvertTo-Json -Depth 4), $utf8)
        return
    }
    if ($Initialize) {
        if (Test-Path -LiteralPath $public) { throw 'Public key already pinned. Refusing to replace it.' }
        if (!(Test-Path -LiteralPath $secret)) {
            $key = $signer.ExportPkcs8PrivateKey()
            try {
                $sealed = [Security.Cryptography.ProtectedData]::Protect($key, $null, 'CurrentUser')
                [void][IO.Directory]::CreateDirectory((Split-Path $secret))
                $file = [IO.File]::Open($secret, 'CreateNew', 'Write', 'None')
                try { $file.Write($sealed, 0, $sealed.Length) } finally { $file.Dispose() }
            } finally { [Array]::Clear($key,0,$key.Length) }
        }
    }
    if ($ActionsKey) {
        if ([string]::IsNullOrWhiteSpace($env:DEVICE_PACK_PKCS8)) { throw 'Missing environment signing key' }
        $key = [Convert]::FromBase64String($env:DEVICE_PACK_PKCS8)
        $env:DEVICE_PACK_PKCS8 = $null
    } else {
        $key = [Security.Cryptography.ProtectedData]::Unprotect([IO.File]::ReadAllBytes($secret), $null, 'CurrentUser')
    }
    try {
        $read = 0
        $signer.ImportPkcs8PrivateKey($key, [ref]$read)
    } finally { [Array]::Clear($key,0,$key.Length) }
    $pub = [Convert]::ToBase64String($signer.Key.Export([Security.Cryptography.CngKeyBlobFormat]::EccPublicBlob))
    if ($Initialize) {
        [IO.File]::WriteAllText($public, $pub, $utf8)
        Write-Host 'Device pack public key pinned. Private key protected by Windows DPAPI (CurrentUser).'
        return
    }
    if ([IO.File]::ReadAllText($public).Trim() -cne $pub) { throw 'Signing key does not match the pinned public key' }
    $sourcePath = (Resolve-Path -LiteralPath $Source).Path
    $bundle = New-SignedBundle $signer ([IO.File]::ReadAllBytes($sourcePath)) $Minimum $Before
    $signer.Dispose()
    $out = Join-Path $repo 'dist/device-packs'
    [void][IO.Directory]::CreateDirectory($out)
    $probe = Join-Path $repo 'dist/x-battery.exe'
    $temp = Join-Path $out ("pending-" + [guid]::NewGuid().ToString('N') + ".json")
    try {
        [IO.File]::WriteAllText($temp, $bundle, $utf8)
        $operation = if ($BatteryHub) { 'pack-batteryhub-verify' } else { 'pack-verify' }
        $filename = if ($BatteryHub) { 'batteryhub-v1.json' } else { 'rapoo-passive-v1.json' }
        & $probe $operation $temp | Out-Host
        if ($LASTEXITCODE) { throw 'Pack failed verification. Rebuild x-battery.exe and check the input.' }
        [IO.File]::Move($temp, "$out/$filename", $true)
    } finally { [IO.File]::Delete($temp) }
    Write-Host "Verified local output: $out/$filename"
} finally { $signer.Dispose() }
