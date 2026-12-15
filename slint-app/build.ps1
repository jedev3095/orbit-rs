# the chain must be broken

[CmdletBinding()]
param([string]$Output = (Join-Path $PSScriptRoot 'Accounts-Slint.exe'), [switch]$Test)
$ErrorActionPreference = 'Stop'
$cargo = Get-Command cargo -ErrorAction SilentlyContinue
if (!$cargo) {
    $candidate = Join-Path ([Environment]::GetFolderPath('UserProfile')) '.cargo/bin/cargo.exe'
    if (!(Test-Path -LiteralPath $candidate)) { throw 'Install the Rust toolchain before building Orbit.' }
    $cargo = Get-Item -LiteralPath $candidate
}
$repoRoot = Split-Path $PSScriptRoot -Parent
$previousTarget = $env:CARGO_TARGET_DIR
$previous = $env:CARGO_ENCODED_RUSTFLAGS
$previousCFlags = $env:CFLAGS
$previousCxxFlags = $env:CXXFLAGS
try {
    # Skia's published Windows libraries use the shared Microsoft runtime.
    $flags = @('-C','target-feature=-crt-static')
    if ($previous) { $flags += $previous.Split([char]31) }
    $userProfileRoot = [Environment]::GetFolderPath('UserProfile')
    $flags += "--remap-path-prefix=$userProfileRoot=/_"
    $flags += "--remap-path-prefix=$repoRoot=/src/accounts"
    $env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]31
    $nativePathMap = '/pathmap:' + $userProfileRoot + '=/_ /d1trimfile:' + $userProfileRoot + '\'
    $env:CFLAGS = "$previousCFlags $nativePathMap".Trim()
    $env:CXXFLAGS = "$previousCxxFlags $nativePathMap".Trim()
    $env:CARGO_TARGET_DIR = Join-Path $repoRoot 'target/slint-accounts'
    Push-Location $repoRoot
    try {
        $compiler = if ($cargo.Source) { $cargo.Source } else { $cargo.FullName }
        & $compiler build --release --locked --manifest-path slint-app/Cargo.toml
        if ($LASTEXITCODE) { throw 'Native release build failed.' }
        if ($Test) {
            & $compiler test --release --locked --manifest-path slint-app/Cargo.toml
            if ($LASTEXITCODE) { throw 'Native tests failed.' }
        }
    } finally { Pop-Location }
} finally {
    $env:CARGO_ENCODED_RUSTFLAGS = $previous
    $env:CARGO_TARGET_DIR = $previousTarget
    $env:CFLAGS = $previousCFlags
    $env:CXXFLAGS = $previousCxxFlags
}
$binary = Join-Path $repoRoot 'target/slint-accounts/release/accounts-slint.exe'
if ($Output) { Copy-Item -LiteralPath $binary -Destination $Output -Force }
Write-Output $Output
