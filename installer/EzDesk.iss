#ifndef AppVersion
  #error Build this with .github\scripts\build-release.ps1
#endif
#define Stage "..\dist\EzDesk"

[Setup]
AppId=EzDesk
AppName=EzDesk
AppVersion={#AppVersion}
AppVerName=EzDesk {#AppVersion}
AppPublisher=alxbdn
AppPublisherURL=https://github.com/alxbdn/EzDesk
AppSupportURL=https://github.com/alxbdn/EzDesk/issues
VersionInfoVersion={#NumericVersion}
VersionInfoProductName=EzDesk
VersionInfoDescription=EzDesk Setup
DefaultDirName={autopf}\EzDesk
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=commandline
UsedUserAreasWarning=no
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
DisableWelcomePage=yes
DisableDirPage=yes
DisableProgramGroupPage=yes
DisableReadyPage=yes
CloseApplications=no
RestartIfNeededByRun=no
WizardStyle=modern dynamic
WizardSizePercent=100,115
WizardSmallImageFile=..\brand\ezdesk-128.png
WizardSmallImageFileDynamicDark=..\brand\ezdesk-128.png
WizardImageFile=done-light.png
WizardImageFileDynamicDark=done-dark.png
SetupIconFile=..\brand\ezdesk.ico
UninstallDisplayIcon={app}\EzDesk.exe
UninstallDisplayName=EzDesk
OutputBaseFilename=EzDesk-setup
Compression=lzma2
SolidCompression=yes

[Messages]
SetupAppTitle=EzDesk Setup
SetupWindowTitle=EzDesk Setup

[Files]
Source: "{#Stage}\EzDesk.exe"; DestDir: "{app}"; Flags: ignoreversion; Check: not IsAdminInstallMode
Source: "{#Stage}\*.dll"; DestDir: "{app}"; Flags: ignoreversion; Check: not IsAdminInstallMode
Source: "{#Stage}\*.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Stage}\EzDesk.exe"; DestDir: "{tmp}\EzDesk"; Flags: ignoreversion; Check: IsAdminInstallMode
Source: "{#Stage}\*.dll"; DestDir: "{tmp}\EzDesk"; Flags: ignoreversion; Check: IsAdminInstallMode
Source: "{#Stage}\admin\install.ps1"; DestDir: "{tmp}\EzDesk\admin"; Flags: ignoreversion; Check: IsAdminInstallMode
Source: "{#Stage}\admin\uninstall.ps1"; DestDir: "{app}"; Flags: ignoreversion; Check: IsAdminInstallMode

[Icons]
Name: "{userprograms}\EzDesk"; Filename: "{app}\EzDesk.exe"; Check: not IsAdminInstallMode

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "EzDesk"; ValueData: """{app}\EzDesk.exe"" --startup"; Flags: uninsdeletevalue; Check: not IsAdminInstallMode

[UninstallDelete]
Type: files; Name: "{app}\EzDesk.exe"; Check: IsAdminInstallMode
Type: files; Name: "{app}\*.dll"; Check: IsAdminInstallMode

[Code]
const
  BM_CLICK = $00F5;
  WM_CLOSE = $0010;
  UninstallKey = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\EzDesk_is1';
  ExplorerSettings = 'Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced';

var
  ModePage: TWizardPage;
  NormalMode, AdminMode: TNewRadioButton;
  Startup, TrayIcon, AllApps: TNewCheckBox;
  Hint: TNewStaticText;
  AdminFailed, SignInNeeded: Boolean;

{ The elevated copy that the first copy starts for admin mode. }
function IsSecondCopy: Boolean;
begin
  Result := IsAdminInstallMode and (ExpandConstant('{param:taskuser|}') <> '');
end;

function AdminModeInstalled: Boolean;
begin
  Result := FileExists(ExpandConstant('{commonpf64}\EzDesk\EzDesk.exe'));
end;

function PowerShell(Params: String; var ExitCode: Integer): Boolean;
begin
  Result := Exec(ExpandConstant('{sys}\WindowsPowerShell\v1.0\powershell.exe'),
    '-NoProfile -ExecutionPolicy Bypass ' + Params, '', SW_HIDE, ewWaitUntilTerminated, ExitCode);
end;

procedure UpdateButtons(Sender: TObject);
var
  Ready: Boolean;
begin
  if AdminMode.Checked then Startup.Checked := True;
  Startup.Enabled := not AdminMode.Checked;
  Ready := Startup.Checked and TrayIcon.Checked and AllApps.Checked;
  if WizardForm.CurPageID = ModePage.ID then begin
    WizardForm.NextButton.Enabled := Ready;
    WizardForm.NextButton.ElevationRequired := AdminMode.Checked and not IsAdminInstallMode;
    Hint.Visible := not Ready;
  end;
end;

function AddText(Top, Left: Integer; Caption: String): TNewStaticText;
begin
  Result := TNewStaticText.Create(ModePage);
  Result.Parent := ModePage.Surface;
  Result.Left := Left;
  Result.Top := Top;
  Result.Width := ModePage.SurfaceWidth - Left;
  Result.AutoSize := False;
  Result.WordWrap := True;
  Result.Caption := Caption;
  Result.AdjustHeight;
end;

function AddMode(var Top: Integer; Caption, Description: String): TNewRadioButton;
var
  Text: TNewStaticText;
begin
  Result := TNewRadioButton.Create(ModePage);
  Result.Parent := ModePage.Surface;
  Result.Top := Top;
  Result.Width := ModePage.SurfaceWidth;
  Result.Height := ScaleY(20);
  Result.Font.Style := [fsBold];
  Result.Caption := Caption;
  Result.OnClick := @UpdateButtons;
  Text := AddText(Top + ScaleY(21), ScaleX(18), Description);
  Top := Text.Top + Text.Height + ScaleY(12);
end;

function AddSetting(var Top: Integer; Caption: String): TNewCheckBox;
begin
  Result := TNewCheckBox.Create(ModePage);
  Result.Parent := ModePage.Surface;
  Result.Top := Top;
  Result.Width := ModePage.SurfaceWidth;
  Result.Height := ScaleY(20);
  Result.Caption := Caption;
  Result.OnClick := @UpdateButtons;
  Top := Top + ScaleY(26);
end;

procedure PutLogoOnTheLeft;
var
  Edge, Gap: Integer;
begin
  Edge := WizardForm.InnerNotebook.Left;
  Gap := ScaleX(14);
  with WizardForm.WizardSmallBitmapImage do begin
    Height := ScaleY(42);
    Width := Height;
    Stretch := True;
    Left := Edge;
    Top := (WizardForm.MainPanel.Height - Height) div 2;
  end;
  WizardForm.PageNameLabel.Left := Edge + WizardForm.WizardSmallBitmapImage.Width + Gap;
  WizardForm.PageNameLabel.Font.Size := 13;
  WizardForm.PageNameLabel.Height := ScaleY(24);
  WizardForm.PageNameLabel.Top := WizardForm.WizardSmallBitmapImage.Top - ScaleY(2);
  WizardForm.PageDescriptionLabel.Left := WizardForm.PageNameLabel.Left;
  WizardForm.PageDescriptionLabel.Top := WizardForm.PageNameLabel.Top + ScaleY(26);
end;

procedure InitializeWizard;
var
  Top: Integer;
  Line: TBevel;
  Installed: Boolean;
begin
  PutLogoOnTheLeft;
  ModePage := CreateCustomPage(wpWelcome, 'Install EzDesk', 'Version {#AppVersion}');
  Top := 0;
  NormalMode := AddMode(Top, 'Normal', 'Works with your usual windows. No admin rights needed.');
  AdminMode := AddMode(Top, 'Admin mode',
    'Also works with windows that run as administrator, such as Task Manager. Windows asks for your permission.');

  Line := TBevel.Create(ModePage);
  Line.Parent := ModePage.Surface;
  Line.Shape := bsTopLine;
  Line.Top := Top + ScaleY(2);
  Line.Width := ModePage.SurfaceWidth;
  Line.Height := ScaleY(2);
  Top := Top + ScaleY(14);

  AddText(Top, 0, 'Recommended settings').Font.Style := [fsBold];
  Top := Top + ScaleY(24);
  Startup := AddSetting(Top, 'Start with Windows');
  TrayIcon := AddSetting(Top, 'Show the desktop number near the clock');
  AllApps := AddSetting(Top, 'Show apps from all desktops on the taskbar');

  Hint := TNewStaticText.Create(WizardForm);
  Hint.Parent := WizardForm;
  Hint.Caption := 'Select all 3 settings.';
  Hint.Left := WizardForm.InnerNotebook.Left;
  Hint.Top := WizardForm.NextButton.Top + (WizardForm.NextButton.Height - Hint.Height) div 2;
  Hint.Anchors := [akLeft, akBottom];
  Hint.Visible := False;

  Installed := RegKeyExists(HKCU, UninstallKey) or AdminModeInstalled or WizardSilent or IsSecondCopy;
  Startup.Checked := Installed;
  TrayIcon.Checked := Installed;
  AllApps.Checked := Installed;
  AdminMode.Checked := AdminModeInstalled or IsAdminInstallMode;
  NormalMode.Checked := not AdminMode.Checked;
  NormalMode.Enabled := not AdminMode.Checked or not AdminModeInstalled;
end;

procedure ShowDonePicture;
var
  Picture: TBitmapImage;
  Text: TNewStaticText;
begin
  Picture := WizardForm.WizardBitmapImage2;
  Picture.Left := 0;
  Picture.Top := 0;
  Picture.Width := WizardForm.FinishedPage.ClientWidth;
  Picture.Height := Picture.Width * 230 div 497;
  Picture.Stretch := True;

  Text := WizardForm.FinishedHeadingLabel;
  Text.Left := WizardForm.InnerNotebook.Left;
  Text.Width := Picture.Width - 2 * Text.Left;
  Text.Top := Picture.Height + ScaleY(18);
  Text.Caption := 'EzDesk is ready';
  Text.AdjustHeight;

  WizardForm.FinishedLabel.Left := Text.Left;
  WizardForm.FinishedLabel.Width := Text.Width;
  WizardForm.FinishedLabel.Top := Text.Top + Text.Height + ScaleY(8);
  WizardForm.FinishedLabel.Caption :=
    'Hold a window by its title bar, then bring it to the edge of the screen. The next desktop opens with it.';
  if SignInNeeded or (ExpandConstant('{param:signin|0}') = '1') then
    WizardForm.FinishedLabel.Caption := WizardForm.FinishedLabel.Caption + #13#10#13#10 +
      'The taskbar shows apps from all desktops after you sign in again.';
  WizardForm.FinishedLabel.AdjustHeight;
  WizardForm.NextButton.Left := WizardForm.CancelButton.Left;
end;

procedure CurPageChanged(CurPageID: Integer);
begin
  Hint.Visible := False;
  WizardForm.NextButton.ElevationRequired := False;
  if CurPageID = ModePage.ID then begin
    WizardForm.NextButton.Caption := SetupMessage(msgButtonInstall);
    WizardForm.BackButton.Visible := False;
    UpdateButtons(nil);
    if IsSecondCopy then
      PostMessage(WizardForm.NextButton.Handle, BM_CLICK, 0, 0);
  end else if CurPageID = wpInstalling then begin
    WizardForm.PageNameLabel.Caption := 'Installing EzDesk';
    WizardForm.PageDescriptionLabel.Caption := 'This takes a few seconds.';
  end else if CurPageID = wpFinished then
    ShowDonePicture;
end;

{ These belong to the person at the screen, so the copy without admin rights writes them.
  Explorer reads the taskbar setting at sign-in: only the Settings app can change it live.
  EzDesk reads ShowTrayIcon at its next start: Windows knows the icon only after EzDesk shows it. }
procedure ApplyRecommendedSettings;
var
  Folder: String;
  Filter: Cardinal;
begin
  if not RegQueryDWordValue(HKCU, ExplorerSettings, 'VirtualDesktopTaskbarFilter', Filter) or (Filter <> 0) then
    SignInNeeded := True;
  Folder := ExpandConstant('{userappdata}\EzDesk');
  ForceDirectories(Folder);
  SetIniInt('EzDesk', 'ShowTrayIcon', 1, Folder + '\settings.ini');
  RegWriteDWordValue(HKCU, ExplorerSettings, 'VirtualDesktopTaskbarFilter', 0);
end;

procedure RemoveNormalMode;
var
  Uninstaller: String;
  ExitCode: Integer;
begin
  if RegQueryStringValue(HKCU, UninstallKey, 'UninstallString', Uninstaller) then
    Exec(RemoveQuotes(Uninstaller), '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART', '', SW_HIDE, ewWaitUntilTerminated, ExitCode);
end;

procedure InstallAdminMode;
var
  Started: Boolean;
  Verb: String;
  Params: String;
  ExitCode: Integer;
begin
  ApplyRecommendedSettings;
  Params := Format('/ALLUSERS /taskuser="%s\%s"', [GetEnv('USERDOMAIN'), GetUserNameString]);
  if SignInNeeded then Params := Params + ' /signin=1';
  if WizardSilent then Params := Params + ' /VERYSILENT /SUPPRESSMSGBOXES';
  if ExpandConstant('{param:log|}') <> '' then
    Params := Params + Format(' /LOG="%s.admin.txt"', [ExpandConstant('{param:log}')]);
  WizardForm.Hide;
  Verb := 'runas';
  if IsAdmin then Verb := 'open';
  Started := ShellExec(Verb, ExpandConstant('{srcexe}'), Params, '', SW_SHOWNORMAL, ewWaitUntilTerminated, ExitCode);
  Log(Format('Admin copy started: %d, exit code: %d', [Ord(Started), ExitCode]));
  if Started and (ExitCode = 0) then begin
    RemoveNormalMode;
    WizardForm.Close;
  end else
    WizardForm.Show;
end;

procedure CancelButtonClick(CurPageID: Integer; var Cancel, Confirm: Boolean);
begin
  if CurPageID = ModePage.ID then Confirm := False;
end;

function NextButtonClick(CurPageID: Integer): Boolean;
begin
  Result := True;
  if (CurPageID = ModePage.ID) and AdminMode.Checked and not IsAdminInstallMode then begin
    InstallAdminMode;
    Result := False;
  end;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Running: HWND;
  I: Integer;
begin
  Result := '';
  if IsAdminInstallMode then Exit;
  Running := FindWindowByClassName('EzDeskMain');
  if Running = 0 then Exit;
  PostMessage(Running, WM_CLOSE, 0, 0);
  for I := 1 to 50 do begin
    if FindWindowByClassName('EzDeskMain') = 0 then begin
      Sleep(300);
      Exit;
    end;
    Sleep(100);
  end;
  Result := 'EzDesk is still open. Right-click its number near the clock, select Exit, then try again.';
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  ExitCode: Integer;
  Output: AnsiString;
  LogFile: String;
begin
  if CurStep <> ssPostInstall then Exit;
  if not IsAdminInstallMode then begin
    ApplyRecommendedSettings;
    Exec(ExpandConstant('{app}\EzDesk.exe'), '', ExpandConstant('{app}'), SW_SHOWNORMAL, ewNoWait, ExitCode);
    Exit;
  end;
  LogFile := ExpandConstant('{tmp}\install.log');
  ExitCode := 1;
  PowerShell(Format('-File "%s" -InstallDir "%s" -User "%s" -Log "%s"', [ExpandConstant('{tmp}\EzDesk\admin\install.ps1'),
    ExpandConstant('{app}'), ExpandConstant('{param:taskuser|{%USERDOMAIN}\{username}}'), LogFile]), ExitCode);
  AdminFailed := ExitCode <> 0;
  LoadStringFromFile(LogFile, Output);
  Log(String(Output));
  if AdminFailed then
    SuppressibleMsgBox('Admin mode did not install.' + #13#10#13#10 + String(Output), mbError, MB_OK, IDOK);
end;

function GetCustomSetupExitCode: Integer;
begin
  Result := 0;
  if AdminFailed then Result := 9;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  ExitCode: Integer;
begin
  if CurUninstallStep <> usUninstall then Exit;
  if IsAdminInstallMode then
    PowerShell(Format('-File "%s" -InstallDir "%s" -KeepFolder', [ExpandConstant('{app}\uninstall.ps1'), ExpandConstant('{app}')]), ExitCode)
  else
    PowerShell(Format('-Command "Get-Process EzDesk -ErrorAction SilentlyContinue | Where-Object Path -eq ''%s'' | Stop-Process -Force; Start-Sleep -Milliseconds 800"', [ExpandConstant('{app}\EzDesk.exe')]), ExitCode);
end;
