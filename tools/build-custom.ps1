[CmdletBinding()]
param([switch] $Offline, [switch] $SkipTests)

$ErrorActionPreference = 'Stop'
$project = Split-Path $PSScriptRoot -Parent
$toolchain = Join-Path $env:USERPROFILE '.rustup\toolchains\stable-x86_64-pc-windows-gnu\bin'
$compiler = 'E:\AICache\mingw64\bin'
$build = Join-Path $project '.build'
$variables = @('PATH','RUSTC','RUSTDOC','CARGO_HOME','CARGO_TARGET_DIR','TEMP','TMP','APPDATA','LOCALAPPDATA')
$saved = @{}
foreach ($name in $variables) { $saved[$name] = [Environment]::GetEnvironmentVariable($name, 'Process') }
Push-Location $project
try {
    $env:PATH = "$toolchain;$compiler;$env:PATH"
    $env:RUSTC = Join-Path $toolchain 'rustc.exe'
    $env:RUSTDOC = Join-Path $toolchain 'rustdoc.exe'
    $env:CARGO_HOME = Join-Path $build 'cargo-home'
    $env:CARGO_TARGET_DIR = Join-Path $build 'target'
    $env:TEMP = Join-Path $build 'tmp'
    $env:TMP = $env:TEMP
    $env:APPDATA = Join-Path $build 'test-profile\roaming'
    $env:LOCALAPPDATA = Join-Path $build 'test-profile\local'
    foreach ($path in @($env:CARGO_HOME,$env:CARGO_TARGET_DIR,$env:TEMP,$env:APPDATA,$env:LOCALAPPDATA)) {
        New-Item -ItemType Directory -Force -Path $path | Out-Null
    }
    $cargo = Join-Path $toolchain 'cargo.exe'
    $arguments = @('--release','--locked')
    $testArguments = @('--locked')
    if ($Offline) { $arguments += '--offline' }
    if ($Offline) { $testArguments += '--offline' }
    if (-not $SkipTests) {
        & $cargo test @testArguments --bins -- --test-threads=1 --quiet
        if ($LASTEXITCODE -ne 0) { throw 'Regression tests failed.' }
        & $cargo test @testArguments -p batteryhub --lib -- --test-threads=1 --quiet
        if ($LASTEXITCODE -ne 0) { throw 'BatteryHub protocol tests failed.' }
    }
    & $cargo build @arguments
    if ($LASTEXITCODE -ne 0) { throw 'Release build failed.' }
    & (Join-Path $PSScriptRoot 'check-release.ps1') -Executable (Join-Path $env:CARGO_TARGET_DIR 'release\x-battery.exe')
} finally {
    Pop-Location
    foreach ($name in $variables) { [Environment]::SetEnvironmentVariable($name, $saved[$name], 'Process') }
}
