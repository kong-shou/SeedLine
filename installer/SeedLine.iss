; SeedLine v1.0.0 — Inno Setup 6 Installer Script
; Build on any machine with Inno Setup 6 (ISCC.exe):
;   ISCC.exe installer\SeedLine.iss
; Or override source binary path:
;   ISCC.exe /DSourceExe="..\dist\SeedLine-v1.0.0-windows-x64.exe" installer\SeedLine.iss

#define MyAppName "SeedLine"
#define MyAppVersion "1.0.0"
#define MyAppPublisher "SeedLine Contributors"
#define MyAppURL "https://github.com/kong-shou/SeedLine"
#define MyAppExeName "seedline.exe"
#ifndef SourceExe
  #define SourceExe "..\target\release\seedline.exe"
#endif

[Setup]
AppId={{7A9B5B4A-49D1-4D88-9F8E-6C15E3C2A801}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppVerName={#MyAppName} {#MyAppVersion}
AppPublisher={#MyAppPublisher}
AppPublisherURL={#MyAppURL}
AppSupportURL={#MyAppURL}
AppUpdatesURL={#MyAppURL}/releases
DefaultDirName={localappdata}\Programs\{#MyAppName}
DefaultGroupName={#MyAppName}
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\dist
OutputBaseFilename=SeedLine-v{#MyAppVersion}-windows-x64-setup
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
ChangesEnvironment=yes
UninstallDisplayIcon={app}\{#MyAppExeName}
CloseApplications=yes

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "Create a &Desktop shortcut"; GroupDescription: "Additional shortcuts:"; Flags: unchecked
Name: "addtopath"; Description: "Add SeedLine to user &PATH (enables 'seedline' CLI and MCP everywhere)"; GroupDescription: "System integration:"
Name: "autostart"; Description: "Launch SeedLine automatically at &Windows startup"; GroupDescription: "System integration:"; Flags: unchecked
Name: "installskill"; Description: "Install universal Agent Skill to %USERPROFILE%\.agents\skills\seedline"; GroupDescription: "AI Agent integration:"; Flags: unchecked

[Files]
Source: "{#SourceExe}"; DestDir: "{app}"; DestName: "{#MyAppExeName}"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\CHANGELOG.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\skills\seedline\*"; DestDir: "{app}\skills\seedline"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "..\skills\seedline\*"; DestDir: "{%USERPROFILE}\.agents\skills\seedline"; Tasks: installskill; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{autoprograms}\{#MyAppName}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"
Name: "{autoprograms}\{#MyAppName}\Uninstall {#MyAppName}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "{#MyAppName}"; ValueData: """{app}\{#MyAppExeName}"""; Tasks: autostart; Flags: uninsdeletevalue

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "Launch {#MyAppName}"; Flags: nowait postinstall skipifsilent

[Code]
const
  EnvironmentKey = 'Environment';

procedure AddToUserPath(DirToAdd: string);
var
  Paths: string;
begin
  if not RegQueryStringValue(HKCU, EnvironmentKey, 'Path', Paths) then
    Paths := '';

  if Pos(';' + Lowercase(DirToAdd) + ';', ';' + Lowercase(Paths) + ';') > 0 then
    Exit;

  if (Length(Paths) > 0) and (Paths[Length(Paths)] <> ';') then
    Paths := Paths + ';';
  Paths := Paths + DirToAdd;

  RegWriteExpandStringValue(HKCU, EnvironmentKey, 'Path', Paths);
end;

procedure RemoveFromUserPath(DirToRemove: string);
var
  Paths, LowerPaths, LowerTarget: string;
  P, Len: Integer;
begin
  if not RegQueryStringValue(HKCU, EnvironmentKey, 'Path', Paths) then
    Exit;

  LowerTarget := Lowercase(DirToRemove);
  LowerPaths := Lowercase(Paths);

  P := Pos(';' + LowerTarget + ';', ';' + LowerPaths + ';');
  while P > 0 do
  begin
    Len := Length(DirToRemove);
    if (P > 1) and (Paths[P - 1] = ';') then
    begin
      Delete(Paths, P - 1, Len + 1);
    end
    else if (P + Len <= Length(Paths)) and (Paths[P + Len] = ';') then
    begin
      Delete(Paths, P, Len + 1);
    end
    else
    begin
      Delete(Paths, P, Len);
    end;
    LowerPaths := Lowercase(Paths);
    P := Pos(';' + LowerTarget + ';', ';' + LowerPaths + ';');
  end;

  RegWriteExpandStringValue(HKCU, EnvironmentKey, 'Path', Paths);
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if (CurStep = ssPostInstall) and WizardIsTaskSelected('addtopath') then
    AddToUserPath(ExpandConstant('{app}'));
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  // Note: User data (%APPDATA%\SeedLine\registry.json) and project .project-log/ directories
  // are intentionally preserved on uninstall.
  if CurUninstallStep = usPostUninstall then
    RemoveFromUserPath(ExpandConstant('{app}'));
end;
