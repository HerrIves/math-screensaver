#ifndef PayloadDir
  #error "Supply validated payload with /DPayloadDir=<path>"
#endif
#ifndef OutputDir
  #error "Supply isolated output with /DOutputDir=<path>"
#endif
#define AppVersion "1.0.0"
[Setup]
AppId={{E67F44CA-3110-4A00-BA4D-78DF9761A440}
AppName=MathSaver
AppVersion={#AppVersion}
AppPublisher=HerrIves
AppPublisherURL=https://github.com/HerrIves/math-screensaver
AppSupportURL=https://github.com/HerrIves/math-screensaver/issues
DefaultDirName={localappdata}\Programs\MathSaver
DefaultGroupName=MathSaver
DisableDirPage=yes
DisableProgramGroupPage=yes
UsePreviousAppDir=no
UsePreviousTasks=no
PrivilegesRequired=lowest
SetupArchitecture=x64
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
WizardStyle=modern
OutputDir={#OutputDir}
OutputBaseFilename=MathSaver-1.0.0-Windows-x64-Setup
Compression=lzma2
SolidCompression=yes
UninstallDisplayIcon={app}\math-saver-native.exe
CloseApplications=no
RestartApplications=no
LicenseFile={#PayloadDir}\LICENSE.txt
VersionInfoVersion=1.0.0.0
VersionInfoDescription=MathSaver setup (unsigned)
VersionInfoCompany=HerrIves
[Tasks]
Name: "registerscreensaver"; Description: "Select MathSaver as this user's Windows screen saver (does not enable the timer)"; Flags: unchecked
[Files]
Source: "{#PayloadDir}\math-saver-native.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#PayloadDir}\MathSaver.scr"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#PayloadDir}\BUILD-INFO.json"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#PayloadDir}\LICENSE.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#PayloadDir}\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#PayloadDir}\licenses\*"; DestDir: "{app}\licenses"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "{#PayloadDir}\evidence\windows-imports.txt"; DestDir: "{app}\evidence"; Flags: ignoreversion
[Icons]
Name: "{userprograms}\MathSaver\Preview"; Filename: "{app}\math-saver-native.exe"; Parameters: "--window"; WorkingDir: "{app}"
Name: "{userprograms}\MathSaver\Settings"; Filename: "{app}\math-saver-native.exe"; Parameters: "/c"; WorkingDir: "{app}"
Name: "{userprograms}\MathSaver\Uninstall"; Filename: "{uninstallexe}"
[Code]
const
  DesktopKey = 'Control Panel\Desktop';
  SaverName = 'SCRNSAVE.EXE';
  StateKey = 'Software\HerrIves\MathSaverInstaller';
  BackupName = 'PreviousSaver';

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  { Keep the install folder separate from profiles even with /DIR. }
  Result := '';
  if CompareText(ExpandConstant('{app}'), ExpandConstant('{localappdata}\Programs\MathSaver')) <> 0 then
    Result := 'MathSaver uses the separate per-user Programs\MathSaver installation directory.';
end;

function OwnSaver(const Value: String): Boolean;
var
  OwnPath, ShortPath: String;
begin
  OwnPath := ExpandConstant('{app}\MathSaver.scr');
  Result := CompareText(Value, OwnPath) = 0;
  if not Result and FileExists(OwnPath) then begin
    { Match only the actual short alias generated from our existing file.
      Do not canonicalize an arbitrary registry value or recognize another
      saver by its filename, contents or parent directory. }
    ShortPath := GetShortName(OwnPath);
    Result := (CompareText(ShortPath, OwnPath) <> 0) and
      FileExists(ShortPath) and (CompareText(Value, ShortPath) = 0);
  end;
end;

procedure WarnRegistration(const Reason: String);
begin
  Log(Reason);
  if not WizardSilent then
    MsgBox(Reason + #13#10 + 'MathSaver is installed, and you can still use Preview or Settings.', mbInformation, MB_OK);
end;

procedure SelectSaver;
var
  Current, PreviousBackup, Snapshot: String;
  HadBackup, HadCurrent: Boolean;
begin
  HadCurrent := RegQueryStringValue(HKCU, DesktopKey, SaverName, Current);
  if not HadCurrent and RegValueExists(HKCU, DesktopKey, SaverName) then begin
    WarnRegistration('The current screen saver setting has an unsupported value. It was not changed.');
    exit;
  end;
  if HadCurrent and OwnSaver(Current) then
    exit;
  HadBackup := RegQueryStringValue(HKCU, StateKey, BackupName, PreviousBackup);
  Snapshot := '0';
  if HadCurrent then Snapshot := '1' + Current;
  { Record a single snapshot before selecting the new file. }
  if not RegWriteStringValue(HKCU, StateKey, BackupName, Snapshot) then begin
    WarnRegistration('Could not save your previous screen saver. It was not changed.');
    exit;
  end;
  if not RegWriteStringValue(HKCU, DesktopKey, SaverName, ExpandConstant('{app}\MathSaver.scr')) then begin
    if HadBackup then
      RegWriteStringValue(HKCU, StateKey, BackupName, PreviousBackup)
    else begin
      RegDeleteValue(HKCU, StateKey, BackupName);
      RegDeleteKeyIfEmpty(HKCU, StateKey);
    end;
    WarnRegistration('Could not select MathSaver. Your existing setting was not changed.');
  end;
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if (CurStep = ssPostInstall) and WizardIsTaskSelected('registerscreensaver') then
    SelectSaver;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Current, Snapshot: String;
  Restored: Boolean;
begin
  if CurUninstallStep <> usUninstall then exit;
  { Do not touch a different current screen saver, timer, or lock policy. }
  if RegQueryStringValue(HKCU, DesktopKey, SaverName, Current) then
    if OwnSaver(Current) then begin
      if RegQueryStringValue(HKCU, StateKey, BackupName, Snapshot) and
         (Copy(Snapshot, 1, 1) = '1') then
        Restored := RegWriteStringValue(HKCU, DesktopKey, SaverName, Copy(Snapshot, 2, Length(Snapshot)))
      else
        Restored := RegDeleteValue(HKCU, DesktopKey, SaverName);
      if not Restored then
        RaiseException('Could not restore the previous screen saver; the uninstall cannot safely continue.');
    end;
  RegDeleteValue(HKCU, StateKey, BackupName);
  RegDeleteKeyIfEmpty(HKCU, StateKey);
end;
