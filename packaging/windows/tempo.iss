; Inno Setup script for the Tempo installer.
; Build it from the repository root after `cargo build --release`:
;   iscc /DAppVersion=0.3.0 packaging\windows\tempo.iss
; The installer is written to target\installer\.
;
; Design:
;  - Installs for the current user only (no administrator prompt) into
;    %LOCALAPPDATA%\Programs\Tempo. Choosing "all users" is still possible.
;  - Your history and settings live in %LOCALAPPDATA%\Tempo and are never
;    touched by installing or upgrading. Installing a newer version over an
;    old one just replaces the program.
;  - Uninstalling removes the program, the shortcuts and the "start with
;    Windows" entry. It asks before touching your data, and the answer
;    defaults to keeping it. A silent uninstall always keeps it.

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif

[Setup]
; Never change this GUID: it is how Windows recognises an upgrade of the same app.
AppId={{B3F6C1D2-5A4E-4C7B-9E21-7D0F3A8C6E15}
AppName=Tempo
AppVersion={#AppVersion}
AppVerName=Tempo {#AppVersion}
AppPublisher=astrilo-monk
AppPublisherURL=https://github.com/astrilo-monk/tempo
AppSupportURL=https://github.com/astrilo-monk/tempo/issues
AppUpdatesURL=https://github.com/astrilo-monk/tempo/releases
DefaultDirName={autopf}\Tempo
DefaultGroupName=Tempo
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
OutputDir=..\..\target\installer
OutputBaseFilename=Tempo-Setup-{#AppVersion}
SetupIconFile=tempo.ico
UninstallDisplayIcon={app}\tempo.ico
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
; If Tempo is running (it may be hidden in the tray), ask to close it first.
CloseApplications=yes
RestartApplications=no

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "Create a &desktop shortcut"; GroupDescription: "Shortcuts:"; Flags: unchecked

[Files]
Source: "..\..\target\release\tempo.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "tempo.ico"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\CHANGELOG.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Tempo"; Filename: "{app}\tempo.exe"; IconFilename: "{app}\tempo.ico"
Name: "{autodesktop}\Tempo"; Filename: "{app}\tempo.exe"; IconFilename: "{app}\tempo.ico"; Tasks: desktopicon

[Registry]
; Tempo's own "Start Tempo when I sign in" setting writes this value. It is not
; created here (ValueType none), only removed again on uninstall.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueName: "Tempo"; ValueType: none; Flags: uninsdeletevalue
; The name Windows shows on Tempo's notifications, created by the app on first use.
Root: HKCU; Subkey: "Software\Classes\AppUserModelId\Tempo.Desktop"; Flags: dontcreatekey uninsdeletekey

[Run]
Filename: "{app}\tempo.exe"; Description: "Start Tempo"; Flags: nowait postinstall skipifsilent

[Code]
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  DataDir: String;
begin
  if CurUninstallStep = usPostUninstall then
  begin
    DataDir := ExpandConstant('{localappdata}\Tempo');
    if DirExists(DataDir) and (not UninstallSilent) then
    begin
      if MsgBox('Tempo has been removed.' + #13#10 + #13#10 +
                'Your history and settings are still saved in:' + #13#10 +
                DataDir + #13#10 + #13#10 +
                'Delete them as well?' + #13#10 +
                'Choose No to keep them. If you install Tempo again later, you carry on where you left off.',
                mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES then
      begin
        DelTree(DataDir, True, True, True);
      end;
    end;
  end;
end;
