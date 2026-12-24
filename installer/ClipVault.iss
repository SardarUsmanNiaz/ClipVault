; Makes ClipVault-Setup.exe with Inno Setup. Run build.ps1 instead of this file.
;
; It installs for the current user only, so it never asks for an administrator.
; test.ps1 passes other values for these, to stay away from the real ClipVault.

#ifndef Name
  #define Name "ClipVault"
#endif
#ifndef Id
  #define Id "{791FC57E-C764-4ADF-91E3-4475875B3687}"
#endif
#ifndef HistoryFolder
  #define HistoryFolder "{localappdata}\ClipVault"
#endif
#ifndef Output
  #define Output "ClipVault-Setup"
#endif

#define Program "..\target\installer\release\clipvault.exe"
#define Version GetStringFileInfo(Program, "ProductVersion")
#define Website "https://github.com/SardarUsmanNiaz/ClipVault"

[Setup]
AppId={{#Id}
AppName={#Name}
AppVersion={#Version}
AppVerName={#Name} {#Version}
AppPublisher=Sardar Usman Niaz
AppPublisherURL={#Website}
AppSupportURL={#Website}/issues
VersionInfoVersion={#Version}
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
DefaultDirName={autopf}\{#Name}
DisableDirPage=yes
DisableProgramGroupPage=yes
; ClipVault has no taskbar window, so it is closed with --quit below instead.
CloseApplications=no
SetupIconFile=..\assets\icon.ico
UninstallDisplayIcon={app}\clipvault.exe
UninstallDisplayName={#Name}
WizardStyle=modern dynamic windows11
WizardImageFile=side.png
WizardImageFileDynamicDark=side.png
WizardSmallImageFile=corner.png
WizardSmallImageFileDynamicDark=corner-dark.png
Compression=lzma2/max
SolidCompression=yes
OutputDir=..\target\installer
OutputBaseFilename={#Output}

[Messages]
WizardReady=Install {#Name}
ReadyLabel1=Your clipboard, with a memory.
ReadyLabel2b=Everything you copy, ready to find and paste again. It never leaves this PC.
FinishedHeadingLabel=[name] is ready
FinishedLabelNoIcons=Copy a few things, then press Win+Alt+V to find them again.
FinishedLabel=Copy a few things, then press Win+Alt+V to find them again.
ClickFinish=

[Files]
Source: "{#Program}"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#Name}"; Filename: "{app}\clipvault.exe"; Comment: "Find and paste what you copied"

[Run]
Filename: "{app}\clipvault.exe"; Description: "Open {#Name}"; Flags: nowait postinstall skipifsilent
; A silent update must not leave ClipVault closed, or copies would be missed.
Filename: "{app}\clipvault.exe"; Parameters: "--hidden"; Flags: nowait; Check: WizardSilent and WasRunning

[Code]
const
  RunKey = 'Software\Microsoft\Windows\CurrentVersion\Run';
  { What "clipvault.exe --quit" answers. }
  Stopped = 0;
  StillRunning = 1;
  StillRunningText = 'ClipVault is still open. Right-click its icon near the clock, choose Quit, and try again.';

var
  Closed: Boolean;

function WasRunning: Boolean;
begin
  Result := Closed;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Code: Integer;
begin
  ExtractTemporaryFile('clipvault.exe');
  if not Exec(ExpandConstant('{tmp}\clipvault.exe'), '--quit', '', SW_HIDE, ewWaitUntilTerminated, Code) then
    Result := 'ClipVault could not start on this PC. ' + SysErrorMessage(Code)
  else if Code = StillRunning then
    Result := StillRunningText
  else if Code = Stopped then
    Closed := True;
end;

{ Starting with Windows is chosen in ClipVault. This only keeps it working when
  an older copy in another folder was registered. }
procedure CurStepChanged(CurStep: TSetupStep);
begin
  if (CurStep = ssPostInstall) and RegValueExists(HKCU, RunKey, '{#Name}') then
    RegWriteStringValue(HKCU, RunKey, '{#Name}', ExpandConstant('"{app}\clipvault.exe" --hidden'));
end;

procedure CloseBeforeUninstall;
var
  Code: Integer;
begin
  while Exec(ExpandConstant('{app}\clipvault.exe'), '--quit', '', SW_HIDE, ewWaitUntilTerminated, Code)
    and (Code = StillRunning) do
    if SuppressibleMsgBox(StillRunningText, mbError, MB_RETRYCANCEL, IDCANCEL) = IDCANCEL then
      Abort;
end;

procedure RemoveFromStartup;
var
  Command: String;
begin
  if RegQueryStringValue(HKCU, RunKey, '{#Name}', Command)
    and (Pos(Lowercase(ExpandConstant('{app}\')), Lowercase(Command)) > 0) then
    RegDeleteValue(HKCU, RunKey, '{#Name}');
end;

{ The history is only deleted when someone clearly asks for it. }
procedure OfferToDeleteHistory;
var
  Folder: String;
begin
  Folder := ExpandConstant('{#HistoryFolder}');
  if DirExists(Folder) and (SuppressibleMsgBox(
    'Do you also want to delete your saved clipboard history, including pinned items?' + #13#10#13#10 +
    'This can''t be undone. Choose No to keep it for the next time you install ClipVault.',
    mbConfirmation, MB_YESNO or MB_DEFBUTTON2, IDNO) = IDYES) then
    DelTree(Folder, True, True, True);
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usUninstall then
  begin
    CloseBeforeUninstall;
    RemoveFromStartup;
  end
  else if CurUninstallStep = usPostUninstall then
    OfferToDeleteHistory;
end;
