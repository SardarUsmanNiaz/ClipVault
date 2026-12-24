# Makes target\installer\ClipVault-Setup.exe.
# Needs Rust and Inno Setup 6.7 or newer (winget install JRSoftware.InnoSetup).
param([switch]$SkipProgram, [string[]]$Define = @())
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot

$compiler = @(
    "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe"
    "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe"
    "$env:ProgramFiles\Inno Setup 6\ISCC.exe"
) | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $compiler) { throw 'Inno Setup was not found. Install it with: winget install JRSoftware.InnoSetup' }

if (-not $SkipProgram) {
    # A folder of its own, so a ClipVault running from target\release is not in the way.
    cargo build --release --bin clipvault --manifest-path "$root\Cargo.toml" --target-dir "$root\target\installer"
    if ($LASTEXITCODE) { throw 'The program could not be built.' }
}

& $compiler /Q @($Define | ForEach-Object { "/D$_" }) "$PSScriptRoot\ClipVault.iss"
if ($LASTEXITCODE) { throw 'The installer could not be made.' }

if (-not $Define) {
    $setup = Get-Item "$root\target\installer\ClipVault-Setup.exe"
    '{0} ({1:N1} MB)' -f $setup.FullName, ($setup.Length / 1MB)
    'SHA-256: ' + (Get-FileHash $setup -Algorithm SHA256).Hash.ToLower()
}
