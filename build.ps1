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
    $link.WorkingDirectory = $PSScriptRoot
    $link.IconLocation = "$target,0"
    $link.Save()
}
Write-Output $binary
