; The installer. scripts\installer.ps1 builds it, and gives it the program in Exe and the folder in Output.

#define Version GetStringFileInfo(Exe, "ProductVersion")

[Setup]
; Never change it: it is how an update finds the version installed.
AppId={{98934955-57FD-411E-A06F-35D7A6F3C880}
AppName=PickyZone
AppVersion={#Version}
AppVerName=PickyZone {#Version}
AppPublisher=Felipe Vogt
AppPublisherURL=https://github.com/felipevogtf/pickyzone
VersionInfoVersion={#Version}
; Only for this user, so it needs no administrator.
PrivilegesRequired=lowest
DefaultDirName={autopf}\PickyZone
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.22000
; The code below closes PickyZone: its windows are hidden, and Windows does not close those.
CloseApplications=no
SetupIconFile=..\assets\icon.ico
UninstallDisplayIcon={app}\pickyzone.exe
WizardStyle=modern
ShowLanguageDialog=no
OutputDir={#Output}
OutputBaseFilename=PickyZone_{#Version}_x64-setup

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "es"; MessagesFile: "compiler:Languages\Spanish.isl"

[CustomMessages]
en.StillOpen=PickyZone is still open. Close it from its icon in the tray and try again.
es.StillOpen=PickyZone sigue abierta. Ciérrala desde su icono en la bandeja e inténtalo de nuevo.

[Files]
Source: "{#Exe}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "..\THIRD_PARTY_LICENSES.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\PickyZone"; Filename: "{app}\pickyzone.exe"

; The program writes these: here they are only removed with it.
[Registry]
Root: HKCU; Subkey: "Software\PickyZone"; Flags: dontcreatekey uninsdeletekey
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "PickyZone"; Flags: dontcreatekey uninsdeletevalue
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run"; ValueType: none; ValueName: "PickyZone"; Flags: dontcreatekey uninsdeletevalue

[Run]
Filename: "{app}\pickyzone.exe"; Description: "{cm:LaunchProgram,PickyZone}"; Flags: nowait postinstall skipifsilent

[Code]
const
  WM_CLOSE = $0010;
  { Of the settings, the session and the program, as in src\main.rs. }
  Mutexes = 'Local\PickyZoneSettings,Local\PickyZoneSession,Local\PickyZone';

procedure CloseWindow(const ClassName: String);
var
  Window: HWND;
begin
  Window := FindWindowByClassName(ClassName);
  if Window <> 0 then
    PostMessage(Window, WM_CLOSE, 0, 0);
end;

{ False if it is still open after five seconds. }
function ClosePickyZone: Boolean;
var
  Tries: Integer;
begin
  for Tries := 1 to 50 do
  begin
    if not CheckForMutexes(Mutexes) then
      Break;
    { Again each time: one that is opening has no window yet. }
    CloseWindow('PickyZoneSettings');
    CloseWindow('PickyZoneSession');
    CloseWindow('PickyZone');
    Sleep(100);
  end;
  { The mutex goes a little before the process, and the uninstaller tries to delete the program only once. }
  Sleep(500);
  Result := not CheckForMutexes(Mutexes);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  if not ClosePickyZone then
    Result := CustomMessage('StillOpen');
end;

{ Right after the user confirms. }
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if (CurUninstallStep = usAppMutexCheck) and not ClosePickyZone then
  begin
    SuppressibleMsgBox(CustomMessage('StillOpen'), mbError, MB_OK, IDOK);
    Abort;
  end;
end;
