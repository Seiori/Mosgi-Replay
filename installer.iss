#ifndef Name
  #define Name "Mosgi Replay"
#endif
#ifndef Id
  #define Id "7C0E2F5B-63D1-4B0A-9E1D-52C7A8F4D3B6"
#endif
#ifndef Built
  #define Built "target\release"
  #if Exec("cargo", "build --release --locked", SourcePath) != 0
    #error The app could not be built
  #endif
#endif
#define Program "mosgi-replay.exe"
#define Startup "Software\Microsoft\Windows\CurrentVersion"

[Setup]
AppId={{{#Id}}
AppName={#Name}
AppVersion={#RemoveFileExt(GetVersionNumbersString(AddBackslash(Built) + Program))}
AppVerName={#Name}
AppPublisher=Mosgi
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.19041
DefaultDirName={autopf}\{#Name}
DisableProgramGroupPage=yes
DisableReadyPage=yes
CloseApplications=no
SetupIconFile=assets\favicon.ico
UninstallDisplayIcon={app}\{#Program}
UninstallDisplayName={#Name}
WizardStyle=modern dynamic
Compression=lzma2/max
SolidCompression=yes
OutputDir=target\installer
OutputBaseFilename={#StringChange(Name, " ", "-")}-Setup

[Files]
Source: "{#Built}\{#Program}"; DestDir: "{app}"; Flags: ignoreversion
Source: "libs\libmpv-2.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "licenses\*"; DestDir: "{app}\licenses"; Flags: ignoreversion

[Tasks]
Name: desktop; Description: "Add a desktop shortcut"; Flags: unchecked

[Icons]
Name: "{autoprograms}\{#Name}"; Filename: "{app}\{#Program}"
Name: "{autodesktop}\{#Name}"; Filename: "{app}\{#Program}"; Tasks: desktop

[Registry]
Root: HKCU; Subkey: "{#Startup}\Run"; ValueType: none; ValueName: "{#Name}"; Flags: uninsdeletevalue dontcreatekey
Root: HKCU; Subkey: "{#Startup}\Explorer\StartupApproved\Run"; ValueType: none; ValueName: "{#Name}"; Flags: uninsdeletevalue dontcreatekey
Root: HKCU; Subkey: "Software\Classes\AppUserModelId\{#Name}"; ValueType: none; Flags: uninsdeletekey dontcreatekey

[Run]
Filename: "{app}\{#Program}"; Description: "Open {#Name}"; Flags: postinstall nowait skipifsilent

[UninstallRun]
Filename: "{app}\{#Program}"; Parameters: "--quit"; RunOnceId: "Quit"

[UninstallDelete]
Type: filesandordirs; Name: "{userappdata}\{#Name}\icons"
Type: filesandordirs; Name: "{userappdata}\{#Name}\stills"
Type: filesandordirs; Name: "{userappdata}\{#Name}\update"
Type: files; Name: "{userappdata}\{#Name}\settings.json"
Type: files; Name: "{userappdata}\{#Name}\settings.json.old"
Type: files; Name: "{userappdata}\{#Name}\notification.ico"
Type: dirifempty; Name: "{userappdata}\{#Name}"

[Code]
function InitializeSetup: Boolean;
begin
  Result := FileExists(ExpandConstant('{sys}\mfplat.dll')) and FileExists(ExpandConstant('{sys}\mfreadwrite.dll'));
  if not Result then
    MsgBox('{#Name} needs the Media Feature Pack. Add it in Windows Settings, under Optional features, then run this again.', mbError, MB_OK);
end;

procedure DeinitializeSetup;
var
  Code: Integer;
  Reopen: String;
begin
  Reopen := ExpandConstant('{param:reopen}');
  if Reopen <> '' then
    Exec(Reopen, ExpandConstant('{param:with}'), '', SW_SHOWNORMAL, ewNoWait, Code);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Code: Integer;
begin
  ExtractTemporaryFile('{#Program}');
  Exec(ExpandConstant('{tmp}\{#Program}'), '--quit', '', SW_HIDE, ewWaitUntilTerminated, Code);
  Result := '';
end;
