# Builds the program and its package for Microsoft Store, which signs it, in target\msix. Needs PowerShell 7 and the
# Windows SDK. The folder target\msix\layout can be tried with Add-AppxPackage -Register, in developer mode.
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
Set-Location (Split-Path $PSScriptRoot)

$sdk = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\10.*\x64\makeappx.exe" -ErrorAction Ignore |
    Sort-Object { [version]$_.Directory.Parent.Name } | Select-Object -Last 1 -ExpandProperty DirectoryName
if (-not $sdk) { throw 'Install the Windows SDK first' }

cargo build --release --locked
$metadata = cargo metadata --no-deps --format-version 1 | ConvertFrom-Json
$version = $metadata.packages[0].version
$output = "$($metadata.target_directory)\msix"
$layout = "$output\layout"
if (Test-Path $output) { Remove-Item $output -Recurse -Force }
New-Item $layout -ItemType Directory | Out-Null
Copy-Item "$($metadata.target_directory)\release\pickyzone.exe", THIRD_PARTY_LICENSES.txt $layout
Copy-Item LICENSE "$layout\LICENSE.txt"
Copy-Item msix\Assets $layout -Recurse
# The Store keeps the fourth number for itself.
(Get-Content msix\AppxManifest.xml -Raw).Replace('Version="0.0.0.0"', "Version=`"$version.0`"") |
    Set-Content "$layout\AppxManifest.xml"

$config = "$output\priconfig.xml"
& "$sdk\makepri.exe" createconfig /cf $config /dq en /o | Out-Null
# Everything in the one package: this part would leave the larger images for packages apart.
$xml = [xml](Get-Content $config -Raw)
$xml.resources.RemoveChild($xml.resources.packaging) | Out-Null
$xml.Save($config)
& "$sdk\makepri.exe" new /pr $layout /cf $config /mn "$layout\AppxManifest.xml" /of "$layout\resources.pri" /o | Out-Null
$package = "$output\PickyZone_${version}_x64.msix"
& "$sdk\makeappx.exe" pack /d $layout /p $package /o | Out-Null
$package
