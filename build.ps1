# Builds Orbit and points the Start menu shortcut at the result.
#   .\build.ps1            the gpui app, on your real accounts
#   .\build.ps1 -WebView   the older WebView dashboard
[CmdletBinding()]
param([string]$Output = '', [switch]$WebView)
$ErrorActionPreference = 'Stop'
$cargo = Get-Command cargo -ErrorAction SilentlyContinue
$compiler = if ($cargo) { $cargo.Source } else {
    Join-Path ([Environment]::GetFolderPath('UserProfile')) '.cargo/bin/cargo.exe'
}
if (!(Test-Path -LiteralPath $compiler)) { throw 'Install the Rust toolchain before building Orbit.' }

if ($WebView) {
    $project = $PSScriptRoot
    $binary = Join-Path $project 'target/release/orbit.exe'
    $arguments = ''
} else {
    $project = Join-Path $PSScriptRoot 'gpui-app'
    $binary = Join-Path $project 'target/release/orbit-gpui.exe'
    $arguments = '--real-data'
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
    # Run from the project folder, so its own rust-toolchain.toml applies.
    Push-Location $project
    try {
        & $compiler build --release --locked
        if ($LASTEXITCODE) { throw 'Orbit release build failed. If Orbit is open, close it and try again.' }
    } finally { Pop-Location }
} finally {
    $env:CARGO_ENCODED_RUSTFLAGS = $previous
    $env:CFLAGS = $previousCFlags
    $env:CXXFLAGS = $previousCxxFlags
}
if ($Output) { Copy-Item -LiteralPath $binary -Destination $Output -Force }

# Keep the Start menu shortcut on the build that was just made.
$programs = [Environment]::GetFolderPath('Programs')
$shell = New-Object -ComObject WScript.Shell
$links = @(Get-ChildItem -LiteralPath $programs -Filter 'Orbit*.lnk' | Where-Object {
    $shell.CreateShortcut($_.FullName).TargetPath.StartsWith("$PSScriptRoot\", [StringComparison]::OrdinalIgnoreCase)
} | ForEach-Object FullName)
if (!$links) { $links = @(Join-Path $programs 'Orbit.lnk') }
$target = (Resolve-Path -LiteralPath $binary).Path
foreach ($path in $links) {
    $link = $shell.CreateShortcut($path)
    $link.TargetPath = $target
    $link.Arguments = $arguments
    $link.WorkingDirectory = $project
    $link.IconLocation = "$target,0"
    $link.Save()
}
Write-Output $binary
