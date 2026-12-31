param([switch]$Offline, [switch]$SkipTests, [switch]$TestAddons, [switch]$AddonsOnly, [switch]$Installer)
$ErrorActionPreference = 'Stop'
$projectRoot = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
$oldLocation = Get-Location
$mappedDrive = $null
$savedEnv = @{}
$envNames = @('CARGO_HOME','CARGO_TARGET_DIR','TEMP','TMP','CARGO_NET_OFFLINE','CARGO_ENCODED_RUSTFLAGS','RUSTFLAGS','BH_PAYLOAD_DIR')
foreach ($name in $envNames) { $savedEnv[$name] = [Environment]::GetEnvironmentVariable($name, 'Process') }

function Invoke-Cargo([string[]]$CargoArgs) {
    & cargo @CargoArgs
    if ($LASTEXITCODE -ne 0) { throw "cargo $($CargoArgs -join ' ') failed ($LASTEXITCODE)" }
}

try {
    $buildRoot = $projectRoot
    $toolchain = (& rustc -vV) -join "`n"
    if ($LASTEXITCODE -ne 0) { throw 'Rust 1.99 or newer is required.' }
    # GNU windres splits the include path at spaces. A temporary drive alias
    # fixes this without moving files, installing tools or changing the repo.
    if ($projectRoot.Contains(' ') -and $toolchain.Contains('windows-gnu')) {
        foreach ($letter in @('R','Q','P','S','T','U','V','W','X','Y','Z')) {
            if (-not [IO.Directory]::Exists("${letter}:\") -and -not (Get-PSDrive -Name $letter -ErrorAction SilentlyContinue)) {
                & subst.exe "${letter}:" $projectRoot
                if ($LASTEXITCODE -ne 0) { throw 'Could not create temporary build drive.' }
                $mappedDrive = "${letter}:"
                $buildRoot = "${letter}:\"
                break
            }
        }
        if (-not $mappedDrive) { throw 'No free drive letter for the GNU resource compiler.' }
    }
    Set-Location $buildRoot
    $env:CARGO_HOME = Join-Path $buildRoot '.build\cargo-home'
    $env:CARGO_TARGET_DIR = Join-Path $buildRoot '.build\target'
    $env:TEMP = Join-Path $buildRoot '.build\tmp'
    $env:TMP = $env:TEMP
    foreach ($path in @($env:CARGO_HOME,$env:CARGO_TARGET_DIR,$env:TEMP)) { [IO.Directory]::CreateDirectory($path) | Out-Null }
    $flags = @('-C','target-feature=+crt-static',"--remap-path-prefix=$buildRoot=.","--remap-path-prefix=$projectRoot=.")
    $sysroot = (& rustc --print sysroot).Trim()
    $flags += "--remap-path-prefix=$sysroot=rust-toolchain"
    $env:RUSTFLAGS = $null
    $env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]31
    if ($Offline) { $env:CARGO_NET_OFFLINE = 'true' }
    & rustfmt --edition 2024 --check src/drivers/gm3323d.rs src/drivers/attackshark.rs examples/gm3323d_check.rs src/bin/taskbar/peripheral_icons.rs
    if ($LASTEXITCODE -ne 0) { throw 'Formatting check failed.' }
    if (-not $SkipTests -and -not $AddonsOnly) {
        Invoke-Cargo @('test','--release','--locked','--lib','--bins','--','--test-threads=1')
        Invoke-Cargo @('test','--release','--locked','--doc')
    }
    if ($TestAddons -or $AddonsOnly) {
        foreach ($addon in @('components','microphone','music','ping')) {
            Invoke-Cargo @('test','--release','--locked','--manifest-path',"addons/$addon/Cargo.toml",'--target-dir',"$env:CARGO_TARGET_DIR/addons",'--','--test-threads=1')
        }
    }
    if (-not $AddonsOnly) { Invoke-Cargo @('build','--release','--locked','--bins','--example','gm3323d_check') }
    if ($Installer) {
        $env:BH_PAYLOAD_DIR = Join-Path $env:CARGO_TARGET_DIR 'release'
        Invoke-Cargo @('test','--release','--locked','--manifest-path','installer/Cargo.toml','--','--test-threads=1')
        Invoke-Cargo @('build','--release','--locked','--manifest-path','installer/Cargo.toml')
    }
    Write-Output "Built executables: $projectRoot\.build\target\release"
} finally {
    Set-Location $oldLocation
    foreach ($name in $envNames) { [Environment]::SetEnvironmentVariable($name, $savedEnv[$name], 'Process') }
    if ($mappedDrive) { & subst.exe $mappedDrive /D }
}
