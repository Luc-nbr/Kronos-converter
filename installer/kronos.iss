; Eén klik: geen vragen, geen beheerdersrechten, start na afloop vanzelf.
[Setup]
AppId={{6E0B5B0E-5C0B-4B0E-9B53-3C5A3D1D8F41}
AppName=Kronos Converter
AppVersion=1.0.{#Build}
AppPublisher=Kronos
DefaultDirName={localappdata}\Programs\Kronos Converter
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
; De map ligt vast, zodat verwijderen nooit andere bestanden kan raken.
DisableDirPage=yes
DisableProgramGroupPage=yes
DisableReadyPage=yes
DisableFinishedPage=yes
CloseApplications=force
SetupIconFile=kronos.ico
UninstallDisplayIcon={app}\kronos.ico
OutputDir=..\dist
OutputBaseFilename=Kronos-Converter-Setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern

[Languages]
Name: "nl"; MessagesFile: "compiler:Languages\Dutch.isl"

[InstallDelete]
Type: filesandordirs; Name: "{app}\python"
Type: filesandordirs; Name: "{app}\updates"

[Files]
Source: "..\build\*"; DestDir: "{app}"; Flags: recursesubdirs ignoreversion

[Icons]
Name: "{autoprograms}\Kronos Converter"; Filename: "{app}\python\pythonw.exe"; Parameters: """{app}\launcher.pyw"""; WorkingDir: "{app}"; IconFilename: "{app}\kronos.ico"
Name: "{autodesktop}\Kronos Converter"; Filename: "{app}\python\pythonw.exe"; Parameters: """{app}\launcher.pyw"""; WorkingDir: "{app}"; IconFilename: "{app}\kronos.ico"

[Run]
Filename: "{app}\python\pythonw.exe"; Parameters: """{app}\launcher.pyw"""; WorkingDir: "{app}"; Flags: nowait skipifsilent

[UninstallDelete]
Type: filesandordirs; Name: "{app}"
