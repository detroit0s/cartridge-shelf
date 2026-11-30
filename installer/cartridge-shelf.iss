; Windows installer for Cartridge Shelf (Inno Setup 6).
; Built by .github/workflows/windows-installer.yml:  iscc /DBuild=<n> installer\cartridge-shelf.iss
;
; It installs for the current user only (no admin prompt) into
; %LOCALAPPDATA%\Programs\Cartridge Shelf, because the app keeps its library, covers and
; saves in a "data" folder next to itself and needs to write there.
; Only the program and the web files are packed: never anyone's data folder.

#ifndef Build
  #define Build "0"
#endif

[Setup]
AppId={{50282F2A-3687-434F-AA84-B5FEC95275F8}
AppName=Cartridge Shelf
AppVersion=0.1.{#Build}
AppVerName=Cartridge Shelf
AppPublisher=Cartridge Shelf
DefaultDirName={localappdata}\Programs\Cartridge Shelf
DisableProgramGroupPage=yes
DisableDirPage=auto
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
OutputDir=..\dist
OutputBaseFilename=Cartridge-Shelf-Setup
SetupIconFile=..\native\icon.ico
UninstallDisplayIcon={app}\Cartridge Shelf.exe
UninstallDisplayName=Cartridge Shelf
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes
CloseApplications=yes

[Tasks]
Name: desktopicon; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "..\native\target\release\cartridge-shelf.exe"; DestDir: "{app}"; DestName: "Cartridge Shelf.exe"; Flags: ignoreversion
; the shelf itself (own emulators for GB, GBC, GBA, NES, DS) is packed inside the program
; (the workflow builds it with SHELF_PACK), so there is no readable app folder
Source: "edition.json"; DestDir: "{app}"; Flags: ignoreversion
; your own 3D console models (the workflow downloads them from the "installer-models" release)
Source: "..\models\gb.glb"; DestDir: "{app}\models"; Flags: ignoreversion
Source: "..\models\gbc.glb"; DestDir: "{app}\models"; Flags: ignoreversion
Source: "..\models\gba.glb"; DestDir: "{app}\models"; Flags: ignoreversion
Source: "..\models\nes.glb"; DestDir: "{app}\models"; Flags: ignoreversion
Source: "..\models\README.txt"; DestDir: "{app}\models"; Flags: ignoreversion
; Azahar (3DS), Dolphin (GameCube / Wii) and Cemu (Wii U): official builds, portable and set up
; (the workflow fills ..\emulators). Settings the player changes later are kept on reinstall.
Source: "..\emulators\*"; DestDir: "{app}\emulators"; Excludes: "\Dolphin\User\*,\Azahar\user\*,\Cemu\portable\*"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "..\emulators\Dolphin\User\*"; DestDir: "{app}\emulators\Dolphin\User"; Flags: onlyifdoesntexist uninsneveruninstall recursesubdirs createallsubdirs
Source: "..\emulators\Azahar\user\*"; DestDir: "{app}\emulators\Azahar\user"; Flags: onlyifdoesntexist uninsneveruninstall recursesubdirs createallsubdirs
Source: "..\emulators\Cemu\portable\*"; DestDir: "{app}\emulators\Cemu\portable"; Flags: onlyifdoesntexist uninsneveruninstall recursesubdirs createallsubdirs

[InstallDelete]
; earlier versions installed the shelf as readable files: remove them on update
Type: filesandordirs; Name: "{app}\app"

[Icons]
Name: "{autoprograms}\Cartridge Shelf"; Filename: "{app}\Cartridge Shelf.exe"
Name: "{autodesktop}\Cartridge Shelf"; Filename: "{app}\Cartridge Shelf.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\Cartridge Shelf.exe"; Description: "{cm:LaunchProgram,Cartridge Shelf}"; Flags: nowait postinstall skipifsilent

; Uninstalling removes the program but keeps {app}\data (library, saves, save states),
; so reinstalling picks up where the player left off.

[Code]
// The window is drawn by Microsoft Edge WebView2. Windows 11 always has it and almost every
// Windows 10 PC gets it with Edge; if it is missing, say where to get it.
function HasWebView2: Boolean;
var
  v: String;
  k: String;
begin
  k := 'SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}';
  Result :=
    (RegQueryStringValue(HKLM, 'SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}', 'pv', v) and (v <> '') and (v <> '0.0.0.0')) or
    (RegQueryStringValue(HKLM, k, 'pv', v) and (v <> '') and (v <> '0.0.0.0')) or
    (RegQueryStringValue(HKCU, k, 'pv', v) and (v <> '') and (v <> '0.0.0.0'));
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  code: Integer;
begin
  if (CurStep = ssPostInstall) and not HasWebView2 and not WizardSilent then
    if MsgBox('Cartridge Shelf needs Microsoft Edge WebView2, which is missing on this PC.' + #13#10 + #13#10 +
              'Open the download page now? (Get the "Evergreen Bootstrapper".)', mbConfirmation, MB_YESNO) = IDYES then
      ShellExec('open', 'https://developer.microsoft.com/microsoft-edge/webview2/', '', '', SW_SHOWNORMAL, ewNoWait, code);
end;
