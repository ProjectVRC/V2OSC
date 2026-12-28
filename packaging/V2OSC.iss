; Installs for the current user only, so it never asks for administrator rights.
; Your settings live in %LOCALAPPDATA%\V2OSC and are left alone by updating and uninstalling.
[Setup]
AppId={{7B0F5C1E-8D4A-4E57-9C1B-2F6E0A9D5C43}
AppName=V2OSC
AppVersion={#Version}
AppPublisher=Project
DefaultDirName={localappdata}\Programs\V2OSC
PrivilegesRequired=lowest
DisableProgramGroupPage=yes
; A fixed folder, so it can't be pointed at another program's files.
DisableDirPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
AppMutex=V2OSC-single-instance
OutputDir=..\release
OutputBaseFilename=V2OSC-Setup-{#Version}
SetupIconFile=..\assets\v2osc.ico
UninstallDisplayIcon={app}\V2OSC.exe
Compression=lzma2
SolidCompression=yes
WizardStyle=modern

[Code]
// Only clear out old files where a previous V2OSC actually is.
function IsOurFolder(): Boolean;
begin
  Result := FileExists(ExpandConstant('{app}\V2OSC.exe'));
end;

[Tasks]
Name: desktopicon; Description: "Create a desktop shortcut"; Flags: unchecked

[InstallDelete]
Type: filesandordirs; Name: "{app}\_internal"; Check: IsOurFolder

[Files]
Source: "..\build\dist\V2OSC\*"; DestDir: "{app}"; Flags: recursesubdirs ignoreversion

[Icons]
Name: "{userprograms}\V2OSC"; Filename: "{app}\V2OSC.exe"
Name: "{userdesktop}\V2OSC"; Filename: "{app}\V2OSC.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\V2OSC.exe"; Description: "Start V2OSC"; Flags: nowait postinstall skipifsilent
