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
#ifdef SettingsCleanupTest
OutputBaseFilename=MathSaver-settings-cleanup-QA
#else
OutputBaseFilename=MathSaver-1.0.0-Windows-x64-Setup
#endif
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
  DirectoryAttribute = $10;
  ReparsePointAttribute = $400;
  InvalidAttributes = $FFFFFFFF;

var
  DeleteSavedSettings: Boolean;

function ProfileAttributes(const Path: String): Cardinal;
  external 'GetFileAttributesW@kernel32.dll stdcall';
function ProfileDriveType(const Root: String): Cardinal;
  external 'GetDriveTypeW@kernel32.dll stdcall';

function ProfilePath: String;
begin
  { Matches ProjectDirs::from("io", "HerrIves", "MathSaver").data_local_dir().
    Never use a command-line profile, a selected directory or the install path. }
  Result := ExpandConstant('{localappdata}\HerrIves\MathSaver\data');
end;

function SafeProfileDirectory(const Dir: String): Boolean;
var
  Current, Parent: String;
  Attr: Cardinal;
begin
  Result := False;
  if Length(Dir) < 4 then exit;
  if (Dir[2] <> ':') or (Dir[3] <> '\') or
     (Pos('\..\', Dir) <> 0) or (Pos('\.\', Dir) <> 0) or
     (Pos('/', Dir) <> 0) or (Pos('*', Dir) <> 0) or (Pos('?', Dir) <> 0) then exit;
  if ProfileDriveType(Copy(Dir, 1, 3)) <> 3 then exit; { Fixed local drive only. }
  if CompareText(Dir, ExpandConstant('{app}')) = 0 then exit;

  { Reject junctions/symlinks in every existing ancestor, including the
    profile itself, before allowing a recursive deletion. DelTree does
    not descend into reparse-point directories inside this checked root. }
  Current := Dir;
  while True do begin
    Attr := ProfileAttributes(Current);
    if (Attr = InvalidAttributes) or ((Attr and DirectoryAttribute) = 0) or
       ((Attr and ReparsePointAttribute) <> 0) then exit;
    if Length(Current) = 3 then begin
      Result := CompareText(Current, Copy(Dir, 1, 3)) = 0;
      exit;
    end;
    Parent := ExtractFileDir(Current);
    if (Length(Parent) < 3) or (Length(Parent) >= Length(Current)) then exit;
    Current := Parent;
  end;
end;

procedure WarnProfileCleanup(const Reason: String);
begin
  Log(Reason);
  if not UninstallSilent then
    MsgBox(Reason, mbInformation, MB_OK);
end;

procedure RemoveProfile;
var
  Dir: String;
  Attr: Cardinal;
  ErrorCode: Integer;
begin
  Dir := ProfilePath;
  { Uninstall may leave a running/locked executable behind. Do not remove
    settings in that case, and never queue a profile deletion on restart. }
  if FileExists(ExpandConstant('{app}\math-saver-native.exe')) or
     FileExists(ExpandConstant('{app}\MathSaver.scr')) then begin
    WarnProfileCleanup('MathSaver settings were kept because the application was not fully removed.');
    exit;
  end;
  Attr := ProfileAttributes(Dir);
  if Attr = InvalidAttributes then begin
    ErrorCode := DLLGetLastError;
    if (ErrorCode = 2) or (ErrorCode = 3) then
      Log('No MathSaver profile to remove.')
    else
      WarnProfileCleanup('MathSaver settings were kept because the profile path could not be verified.');
    exit;
  end;
  if not SafeProfileDirectory(Dir) then begin
    WarnProfileCleanup('MathSaver settings were kept because the profile path is not a verified local directory.');
    exit;
  end;
  if not DelTree(Dir, True, True, True) then
    WarnProfileCleanup('Some MathSaver settings could not be removed.')
  else
    Log('Deleted the selected MathSaver profile.');
end;

function InitializeUninstall: Boolean;
var
  Form: TSetupForm;
  Description: TNewStaticText;
  Choice: TNewCheckBox;
  ContinueButton, CancelButton: TNewButton;
  Index: Integer;
begin
  Result := True;
  DeleteSavedSettings := False;
  if UninstallSilent then begin
#ifdef SettingsCleanupTest
    { Only the separate non-distributed QA build can simulate the checkbox
      selection or cancellation in a hosted, non-interactive process. }
    for Index := 1 to ParamCount do begin
      if CompareText(ParamStr(Index), '/QA-DELETE-SETTINGS') = 0 then
        DeleteSavedSettings := True;
      if CompareText(ParamStr(Index), '/QA-CANCEL-SETTINGS') = 0 then
        Result := False;
    end;
#endif
    exit;
  end;

  Form := CreateCustomForm(320, 130, True, True);
  try
    Form.Caption := 'MathSaver uninstall options';

    Description := TNewStaticText.Create(Form);
    Description.Parent := Form;
    Description.AutoSize := False;
    Description.WordWrap := True;
    Description.SetBounds(ScaleX(12), ScaleY(10), Form.ClientWidth - ScaleX(24), ScaleY(45));
    Description.Caption := 'Choose whether to keep or delete MathSaver settings for this Windows user. Leave the checkbox unchecked to keep them.';

    Choice := TNewCheckBox.Create(Form);
    Choice.Parent := Form;
    Choice.SetBounds(ScaleX(12), ScaleY(59), Form.ClientWidth - ScaleX(24), ScaleY(20));
    Choice.Caption := 'Delete all saved settings';
    Choice.Checked := False;

    ContinueButton := TNewButton.Create(Form);
    ContinueButton.Parent := Form;
    ContinueButton.Caption := 'Continue';
    ContinueButton.SetBounds(Form.ClientWidth - ScaleX(178), Form.ClientHeight - ScaleY(35), ScaleX(80), ScaleY(23));
    ContinueButton.ModalResult := mrOk;
    ContinueButton.Default := True;

    CancelButton := TNewButton.Create(Form);
    CancelButton.Parent := Form;
    CancelButton.Caption := 'Cancel';
    CancelButton.SetBounds(Form.ClientWidth - ScaleX(92), Form.ClientHeight - ScaleY(35), ScaleX(80), ScaleY(23));
    CancelButton.ModalResult := mrCancel;
    CancelButton.Cancel := True;

    Result := Form.ShowModal = mrOk;
    if Result then DeleteSavedSettings := Choice.Checked;
  finally
    Form.Free;
  end;
end;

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
  if CurUninstallStep = usPostUninstall then begin
    if DeleteSavedSettings then RemoveProfile;
    exit;
  end;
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
