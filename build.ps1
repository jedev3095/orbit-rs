[CmdletBinding()]
param([string]$Output = '')
$ErrorActionPreference = 'Stop'
$cargo = Get-Command cargo -ErrorAction SilentlyContinue
if (!$cargo) {
    $candidate = Join-Path ([Environment]::GetFolderPath('UserProfile')) '.cargo/bin/cargo.exe'
    if (!(Test-Path -LiteralPath $candidate)) { throw 'Install the Rust toolchain before building Orbit.' }
    $cargo = Get-Item -LiteralPath $candidate
}
$previous = $env:CARGO_ENCODED_RUSTFLAGS
$previousCFlags = $env:CFLAGS
$previousCxxFlags = $env:CXXFLAGS
try {
    $flags = @('-C','target-feature=+crt-static')
    if ($previous) { $flags += $previous.Split([char]31) }
    $userProfileRoot = [Environment]::GetFolderPath('UserProfile')
    $flags += "--remap-path-prefix=$userProfileRoot=/_"
    $flags += "--remap-path-prefix=$PSScriptRoot=/src/orbit"
    $env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]31
    $nativePathMap = '/pathmap:' + $userProfileRoot + '=/_ /d1trimfile:' + $userProfileRoot + '\'
    $env:CFLAGS = "$previousCFlags $nativePathMap".Trim()
    $env:CXXFLAGS = "$previousCxxFlags $nativePathMap".Trim()
    Push-Location $PSScriptRoot
    try {
        $compiler = if ($cargo.Source) { $cargo.Source } else { $cargo.FullName }
        & $compiler build --release --locked
        if ($LASTEXITCODE) { throw 'Orbit release build failed.' }
    } finally { Pop-Location }
} finally {
    $env:CARGO_ENCODED_RUSTFLAGS = $previous
    $env:CFLAGS = $previousCFlags
    $env:CXXFLAGS = $previousCxxFlags
}
$binary = Join-Path $PSScriptRoot 'target/release/orbit.exe'
if ($Output) { Copy-Item -LiteralPath $binary -Destination $Output -Force }
Write-Output $binary
