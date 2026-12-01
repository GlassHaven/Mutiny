; Per-user Inno Setup installer for Mutiny on Windows x86_64.
; Requires no UAC elevation (`PrivilegesRequired=lowest`).

#ifndef MyAppVersion
  #define MyAppVersion "1.0.0"
#endif
#ifndef StageDir
  #define StageDir "..\..\dist\win-stage"
#endif
#ifndef OutDir
  #define OutDir "..\..\dist"
#endif

[Setup]
AppId={{8F6D4E29-5C14-4F0E-9C63-31A4E7D8B201}
AppName=Mutiny
AppVersion={#MyAppVersion}
AppPublisher=GlassHaven
AppPublisherURL=https://github.com/GlassHaven/Mutiny
AppSupportURL=https://github.com/GlassHaven/Mutiny/issues
AppUpdatesURL=https://github.com/GlassHaven/Mutiny/releases
DefaultDirName={autopf}\Mutiny
DefaultGroupName=Mutiny
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
LicenseFile={#StageDir}\LICENSE
OutputDir={#OutDir}
OutputBaseFilename=Mutiny-v{#MyAppVersion}-windows-x86_64-setup
SetupIconFile={#StageDir}\Mutiny.ico
UninstallDisplayIcon={app}\mutinyw.exe
Compression=lzma2/fast
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64
ArchitecturesInstallIn64BitMode=x64
ChangesEnvironment=yes

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked
Name: "addtopath"; Description: "Add Mutiny (`mutiny ctl`, `mutiny mcp`) to your user PATH"; GroupDescription: "Command-line integration:"

[Files]
Source: "{#StageDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{autoprograms}\Mutiny"; Filename: "{app}\mutinyw.exe"; WorkingDir: "{%USERPROFILE|{userdocs}}"; IconFilename: "{app}\Mutiny.ico"; Comment: "Pure Rust and GTK4 terminal for humans and agents"
Name: "{autodesktop}\Mutiny"; Filename: "{app}\mutinyw.exe"; WorkingDir: "{%USERPROFILE|{userdocs}}"; IconFilename: "{app}\Mutiny.ico"; Tasks: desktopicon

[Run]
Filename: "{app}\mutinyw.exe"; WorkingDir: "{%USERPROFILE|{userdocs}}"; Description: "{cm:LaunchProgram,Mutiny}"; Flags: nowait postinstall skipifsilent

[Code]
function NeedsAddPath(Param: string): boolean;
var
  OrigPath: string;
begin
  if not RegQueryStringValue(HKEY_CURRENT_USER, 'Environment', 'Path', OrigPath) then
  begin
    Result := True;
    exit;
  end;
  Result := Pos(';' + UpperCase(Param) + ';', ';' + UpperCase(OrigPath) + ';') = 0;
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  OrigPath: string;
  AppDir: string;
begin
  if (CurStep = ssPostInstall) and IsTaskSelected('addtopath') then
  begin
    AppDir := ExpandConstant('{app}');
    if NeedsAddPath(AppDir) then
    begin
      if not RegQueryStringValue(HKEY_CURRENT_USER, 'Environment', 'Path', OrigPath) then
        OrigPath := '';
      if (OrigPath <> '') and (OrigPath[Length(OrigPath)] <> ';') then
        OrigPath := OrigPath + ';';
      OrigPath := OrigPath + AppDir;
      RegWriteExpandStringValue(HKEY_CURRENT_USER, 'Environment', 'Path', OrigPath);
    end;
  end;
end;
