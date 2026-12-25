; Windows installer (Inno Setup 6): dist/fcq as dist/fcq-<version>-windows-x64-setup.exe. ISCC
; /DVersion=<version> packaging/fcq.iss.
; Per user: the bundled gallery-dl updates itself, which Program Files would refuse.
; An update runs the old install's uninstaller first: files the new version dropped mustn't stay to
; be loaded, and the folder may hold the user's own.

#define AppGuid "9EADE643-E8FC-4055-8FB3-834B1211E6C7"

[Setup]
AppId={{{#AppGuid}}
AppName=FCQ
AppVersion={#Version}
AppVerName=FCQ {#Version}
AppPublisher=pnoymnoy
VersionInfoVersion={#Version}
DefaultDirName={autopf}\FCQ
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
; Qt 6.12's minimum: Windows 10 1809 (refused below it with Inno's own message).
MinVersion=10.0.17763
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
UninstallDisplayIcon={app}\fcq.exe
SetupIconFile=..\app\icons\fcq.ico
WizardStyle=modern dynamic
SourceDir=..\dist
OutputDir=.
OutputBaseFilename=fcq-{#Version}-windows-x64-setup
Compression=lzma2
SolidCompression=yes

[Tasks]
Name: desktopicon; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[Files]
Source: "fcq\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs

[Icons]
Name: "{autoprograms}\FCQ"; Filename: "{app}\fcq.exe"
Name: "{autodesktop}\FCQ"; Filename: "{app}\fcq.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\fcq.exe"; Description: "{cm:LaunchProgram,FCQ}"; Flags: nowait postinstall skipifsilent

[Code]
// The uninstaller unpins each shortcut it deletes from the taskbar: they're renamed while it runs.
procedure MoveShortcuts(const From, Dest: String);
begin
  RenameFile(ExpandConstant('{autoprograms}\FCQ') + From, ExpandConstant('{autoprograms}\FCQ') + Dest);
  RenameFile(ExpandConstant('{autodesktop}\FCQ') + From, ExpandConstant('{autodesktop}\FCQ') + Dest);
end;

// Per-user install: the key is in HKCU.
procedure CurStepChanged(CurStep: TSetupStep);
var
  Cmd: String;
  Code, I: Integer;
  Done: Boolean;
begin
  if CurStep <> ssInstall then Exit;
  if not RegQueryStringValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{{#AppGuid}}_is1', 'UninstallString', Cmd) then
  begin
    Log('No previous install: nothing to uninstall');
    Exit;
  end;
  Cmd := RemoveQuotes(Cmd);
  if not FileExists(Cmd) then
  begin
    Log('Previous uninstaller is gone: nothing to uninstall');
    Exit;
  end;
  MoveShortcuts('.lnk', '.lnk.old');
  Done := Exec(Cmd, '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART', '', SW_HIDE, ewWaitUntilTerminated, Code) and (Code = 0);
  MoveShortcuts('.lnk.old', '.lnk');
  if Done then
  begin
    // It deletes its exe a moment after exiting; wait, or that would hit the new one.
    for I := 1 to 100 do
      if FileExists(Cmd) then Sleep(100);
    DeleteFile(Cmd);
  end
  else
  begin
    Log('Previous uninstaller failed, code ' + IntToStr(Code));
    SuppressibleMsgBox('The previous version could not be uninstalled first. Files it left behind stay in the folder.', mbInformation, MB_OK, IDOK);
  end;
end;
