# Builds the release exe and the installer: dist\ZeroDotCalculator-<version>.msi.
# Needs Rust and WiX 5 (dotnet tool install --global wix --version 5.0.2, then
# wix extension add -g WixToolset.Util.wixext/5.0.2).
#
#   powershell -ExecutionPolicy Bypass -File scripts\package.ps1
#   powershell -ExecutionPolicy Bypass -File scripts\package.ps1 -Signer python -SignerArg C:\tools\sign.py
#
# -Signer is an optional program that signs the file passed to it (after -SignerArg, if
# given); it is run on the exe before it goes into the installer, then on the installer.
param([string]$Signer = '', [string]$SignerArg = '')
$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..')

function Invoke-Native([string]$what) {
    if ($LASTEXITCODE -ne 0) { throw "$what failed (exit $LASTEXITCODE)" }
}

function Invoke-Sign([string]$file) {
    if (-not $Signer) { return }
    if ($SignerArg) { & $Signer $SignerArg $file } else { & $Signer $file }
    Invoke-Native "signing $file"
}

$version = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
if (-not $version) { throw 'No version in Cargo.toml' }

# Keep the build machine's folders out of the exe (panic messages name source files).
# The encoded form keeps each flag whole when a path has spaces.
$env:CARGO_ENCODED_RUSTFLAGS = @(
    "--remap-path-prefix=$env:USERPROFILE=~"
    "--remap-path-prefix=$((Get-Location).Path)=."
) -join [char]0x1f
cargo build --release
Invoke-Native 'cargo build'
$exe = (Resolve-Path 'target\release\zerodot.exe').Path
if ([Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($exe)).Contains($env:USERPROFILE)) {
    throw "$exe still contains $env:USERPROFILE"
}
Invoke-Sign $exe

New-Item -ItemType Directory -Force dist | Out-Null
$msi = Join-Path (Get-Location).Path "dist\ZeroDotCalculator-$version.msi"
wix build installer\zerodot.wxs -arch x64 -ext WixToolset.Util.wixext `
    -d "Version=$version" -d "Exe=$exe" -o $msi
Invoke-Native 'wix build'
Invoke-Sign $msi
Write-Output "Built $msi"
