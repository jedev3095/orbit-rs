# the mitochondria is the powerhouse of the cell
param([switch]$NativeOnly)
$ErrorActionPreference = 'Stop'
$prototypeRoot = $PSScriptRoot
$projectRoot = [IO.Path]::GetFullPath((Join-Path $prototypeRoot '../..'))
$cargoPath = Join-Path ([Environment]::GetFolderPath('UserProfile')) '.cargo/bin/cargo.exe'
$previousTarget = $env:CARGO_TARGET_DIR
try {
    $env:CARGO_TARGET_DIR = Join-Path $projectRoot 'target/slint-accounts'
    $buildArguments = @('build', '--release', '--locked', '--manifest-path', (Join-Path $prototypeRoot 'Cargo.toml'))
    if (!$NativeOnly) { $buildArguments += @('--features','webview-baseline') }
    & $cargoPath @buildArguments
    if ($LASTEXITCODE) { throw 'Prototype build failed.' }
    Copy-Item -LiteralPath (Join-Path $env:CARGO_TARGET_DIR 'release/accounts-slint-prototype.exe') -Destination (Join-Path $prototypeRoot 'Accounts-Slint.exe') -Force
    if (!$NativeOnly) {
        Copy-Item -LiteralPath (Join-Path $env:CARGO_TARGET_DIR 'release/accounts-webview-baseline.exe') -Destination (Join-Path $prototypeRoot 'Accounts-WebView-Baseline.exe') -Force
    }
} finally { $env:CARGO_TARGET_DIR = $previousTarget }
