# Builds the program and its installer, in target\installer. Needs PowerShell 7 and Inno Setup 6.
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
Set-Location (Split-Path $PSScriptRoot)

$iscc = @(
    "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe"
    "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe"
) | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) { throw 'Install Inno Setup 6 first: winget install JRSoftware.InnoSetup' }

cargo build --release --locked
$target = (cargo metadata --no-deps --format-version 1 | ConvertFrom-Json).target_directory
$exe = "$target\release\pickyzone.exe"
if ([Text.Encoding]::Latin1.GetString([IO.File]::ReadAllBytes($exe)) -match 'VCRUNTIME\d+\.dll') {
    throw 'The program needs the C runtime, that a new Windows may not have'
}
& $iscc /Q "/DExe=$exe" "/DOutput=$target\installer" installer\pickyzone.iss | Out-Host
(Get-ChildItem "$target\installer\*-setup.exe" | Sort-Object LastWriteTime | Select-Object -Last 1).FullName
