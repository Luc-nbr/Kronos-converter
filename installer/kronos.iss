; Eén klik: geen vragen, geen beheerdersrechten, start na afloop vanzelf.
[Setup]
; Zelfde AppId als versie 1 (Python), zodat die netjes wordt vervangen.
AppId={{6E0B5B0E-5C0B-4B0E-9B53-3C5A3D1D8F41}
AppName=Kronos Converter
AppVersion=2.0.{#Build}
AppPublisher=Kronos
DefaultDirName={localappdata}\Programs\Kronos Converter
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
; De map ligt vast, zodat verwijderen nooit andere bestanden kan raken.
UsePreviousAppDir=no
DisableDirPage=yes
DisableProgramGroupPage=yes
DisableReadyPage=yes
DisableFinishedPage=yes
CloseApplications=force
SetupIconFile=..\src-tauri\icons\icon.ico
UninstallDisplayIcon={app}\Kronos Converter.exe
OutputDir=..\dist
OutputBaseFilename=Kronos-Converter-Setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
SetupLogging=yes

[Languages]
Name: "nl"; MessagesFile: "compiler:Languages\Dutch.isl"

[InstallDelete]
; Resten van versie 1.
Type: filesandordirs; Name: "{app}\python"
Type: filesandordirs; Name: "{app}\updates"
Type: filesandordirs; Name: "{app}\updates-nieuw"
Type: filesandordirs; Name: "{app}\static"
Type: filesandordirs; Name: "{app}\__pycache__"
Type: files; Name: "{app}\*.py"
Type: files; Name: "{app}\launcher.pyw"
Type: files; Name: "{app}\kronos.ico"
Type: files; Name: "{app}\kronos.log"

[Files]
Source: "..\build\*"; DestDir: "{app}"; Flags: recursesubdirs ignoreversion
Source: "..\webview2\MicrosoftEdgeWebview2Setup.exe"; Flags: dontcopy

[Icons]
Name: "{autoprograms}\Kronos Converter"; Filename: "{app}\Kronos Converter.exe"
Name: "{autodesktop}\Kronos Converter"; Filename: "{app}\Kronos Converter.exe"

[Run]
Filename: "{app}\Kronos Converter.exe"; Flags: nowait; Check: Opened

[UninstallDelete]
Type: filesandordirs; Name: "{app}"
Type: filesandordirs; Name: "{localappdata}\nl.kronos.converter"

[Code]
const
  Key = 'Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}';

function HasWebView2: Boolean;
var
  V: String;
begin
  Result := (RegQueryStringValue(HKLM, 'SOFTWARE\WOW6432Node\' + Key, 'pv', V)
    or RegQueryStringValue(HKCU, 'Software\' + Key, 'pv', V)) and (V <> '') and (V <> '0.0.0.0');
end;

function Opened: Boolean;
begin
  Result := Pos('/KRONOSOPEN', Uppercase(GetCmdTail)) > 0;
end;

{ Inno vraagt altijd minstens één klik. Start daarom bij gewoon openen opnieuw in de stille stand:
  dan is er alleen een voortgangsbalk. }
function InitializeSetup: Boolean;
var
  Code: Integer;
begin
  Result := True;
  Log(Format('Opdrachtregel: %s, stil: %d', [GetCmdTail, Ord(WizardSilent)]));
  if Pos('SILENT', Uppercase(GetCmdTail)) = 0 then
  begin
    Result := not Exec(ExpandConstant('{srcexe}'), '/SILENT /KRONOSOPEN', '', SW_SHOWNORMAL, ewNoWait, Code);
    Log(Format('Opnieuw gestart: %d, code %d %s', [Ord(not Result), Code, SysErrorMessage(Code)]));
  end;
end;

{ Tauri tekent zijn venster met WebView2. Windows 11 heeft dat al; op een oude Windows 10 halen we het op. }
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Code: Integer;
begin
  Result := '';
  if HasWebView2 then Exit;
  ExtractTemporaryFile('MicrosoftEdgeWebview2Setup.exe');
  Exec(ExpandConstant('{tmp}\MicrosoftEdgeWebview2Setup.exe'), '/silent /install', '', SW_HIDE, ewWaitUntilTerminated, Code);
  if not HasWebView2 then
    Result := 'Het onderdeel WebView2 van Microsoft kon niet worden geïnstalleerd. Controleer je internetverbinding en probeer het opnieuw.';
end;
