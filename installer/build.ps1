<#
  Builds the app and its installer:
  target/installer/ClaudeCodeArgbStatus-Setup-<version>.exe

  Usage (PowerShell 7):  ./installer/build.ps1 [-Version 0.4.5]

  Without -Version, uses the one in Cargo.toml. Requires Rust and Inno Setup 6
  (winget install JRSoftware.InnoSetup). The release workflow runs this script.
#>
param([string]$Version)

$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot)

if (-not $Version) {
    $Version = [regex]::Match((Get-Content Cargo.toml -Raw), '(?m)^version\s*=\s*"([^"]+)"').Groups[1].Value
}
if ($Version -notmatch '^\d+\.\d+\.\d+$') { throw "invalid version '$Version'" }

# build.rs writes this number into the .exe, and the program reports it.
$env:APP_VERSION = $Version
try {
    cargo build --release --locked
    if ($LASTEXITCODE) { throw 'cargo build failed' }
} finally {
    Remove-Item env:APP_VERSION
}

$iscc = @(
    (Get-Command iscc -ErrorAction SilentlyContinue)?.Source
    "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe"
    "$env:ProgramFiles\Inno Setup 6\ISCC.exe"
    "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe"
) | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
if (-not $iscc) { throw 'Inno Setup 6 not found (winget install JRSoftware.InnoSetup)' }

& $iscc /Qp "/DAppVersion=$Version" installer/setup.iss
if ($LASTEXITCODE) { throw 'ISCC failed' }
