# Build a stand-alone console probe, never a portable release or Store package.
[CmdletBinding()]
param([switch]$Offline)
$ErrorActionPreference = 'Stop'
Push-Location (Split-Path $PSScriptRoot -Parent)
try {
    $options = @('--release', '--locked', '--features', 'adaptation', '--bin', 'x-battery',
                 '--target-dir', 'target/adaptation')
    if ($Offline) { $options += '--offline' }
    foreach ($filter in 'compatibility::', 'adaptation::', 'mcp_access::', 'readonly_table::templates::', 'device_pack::') {
        & cargo test @options $filter -- --test-threads=1
        if ($LASTEXITCODE) { throw "Test failed: $filter" }
    }
    & cargo build @options
    if ($LASTEXITCODE) { throw 'Probe build failed' }
    $exe = 'target/adaptation/release/x-battery.exe'
    $version = & $exe version
    if ($LASTEXITCODE -ne 0 -or $version -notmatch '^X-Battery adaptation ') {
        throw 'Unexpected executable. Refusing to package.'
    }
    & "$PSScriptRoot/test-adaptation-mcp.ps1" -Exe $exe
    $dir = New-Item -ItemType Directory -Force -Path 'dist/adaptation'
    $path = Join-Path $dir.FullName 'x-battery-adapt.exe'
    Copy-Item -LiteralPath $exe -Destination $path
    $sha = (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant()
    [IO.File]::WriteAllText("$path.sha256", "$sha  x-battery-adapt.exe`n", [Text.Encoding]::ASCII)
    Write-Host "$version   $path   SHA256 $sha"
} finally { Pop-Location }
