# Installs, updates and uninstalls PickyZone, and checks what stays each time. Only for GitHub: it would remove the
# PickyZone of this PC and its settings.
param([Parameter(Mandatory)][string]$Setup)
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true') { throw 'Only for GitHub: it removes the PickyZone installed' }

$app = "$env:LOCALAPPDATA\Programs\PickyZone"
$shortcut = "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\PickyZone.lnk"
$settings = 'HKCU:\Software\PickyZone'
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'

function Assert([bool]$ok, [string]$what) {
    if (-not $ok) { throw "FAIL  $what" }
    "ok    $what"
}
function Invoke-Silent([string]$program) {
    $done = Start-Process $program '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART' -Wait -PassThru
    Assert ($done.ExitCode -eq 0) "$(Split-Path $program -Leaf) ends well"
}
function Start-App {
    $started = Start-Process "$app\pickyzone.exe" -PassThru
    Start-Sleep 3
    Assert (-not $started.HasExited) 'the program stays open'
    $started
}

Invoke-Silent $Setup
foreach ($file in "$app\pickyzone.exe", "$app\LICENSE.txt", "$app\THIRD_PARTY_LICENSES.txt", $shortcut) {
    Assert (Test-Path $file) "installed: $(Split-Path $file -Leaf)"
}

# What the program writes when its settings change.
New-Item $settings -Force | Out-Null
Set-ItemProperty $settings Language 'es'
if (-not (Test-Path $run)) { New-Item $run | Out-Null }
Set-ItemProperty $run PickyZone "`"$app\pickyzone.exe`""

$open = Start-App
Invoke-Silent $Setup
Assert $open.HasExited 'the update closes the program'
Assert ((Get-ItemProperty $settings).Language -eq 'es') 'the update keeps the settings'
Assert ($null -ne (Get-ItemProperty $run).PickyZone) 'the update keeps the start with Windows'

$open = Start-App
Invoke-Silent "$app\unins000.exe"
Assert $open.HasExited 'the uninstaller closes the program'
foreach ($left in $app, $shortcut, $settings) {
    Assert (-not (Test-Path $left)) "removed: $left"
}
Assert ($null -eq (Get-ItemProperty $run).PickyZone) 'removed: the start with Windows'
