; Windows-Installer (Inno Setup 6). Installiert nur fuer den angemeldeten
; Benutzer, ohne Administratorrechte. Anmeldung und Einstellungen liegen in
; %LOCALAPPDATA%\rust-matrix-client und bleiben beim Deinstallieren erhalten.
;
; Bauen (aus dem Wurzelverzeichnis, nach dem Release-Build):
;   ISCC /DAppVersion=0.1.0 /DAppExe=..\..\target\release\rmc-desktop.exe crates\rmc-desktop\installer.iss

#ifndef AppVersion
  #error AppVersion fehlt
#endif
#ifndef AppExe
  #define AppExe "..\..\target\release\rmc-desktop.exe"
#endif
; Wie APP_NAME in crates/rmc-ui/src/app.rs.
#define AppName "Matrix"
; Wie APP_ID in crates/rmc-ui/src/app.rs.
#define AppUserModelId "rust-matrix-client"

[Setup]
; Nie aendern: daran erkennt Windows Updates derselben App.
AppId={{8F3C2B1A-6D4E-4B7F-9A51-2C7E0D9B4A63}
AppName={#AppName}
AppVersion={#AppVersion}
AppPublisher=theo687
AppPublisherURL=https://github.com/theo687/rmc
DefaultDirName={localappdata}\Programs\rust-matrix-client
DisableProgramGroupPage=yes
DisableDirPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
SetupIconFile=assets\app-icon.ico
UninstallDisplayIcon={app}\rmc-desktop.exe
UninstallDisplayName={#AppName}
OutputDir=..\..\dist
OutputBaseFilename=rmc-setup-windows-x86_64
Compression=lzma2
SolidCompression=yes
WizardStyle=modern

[Languages]
Name: "de"; MessagesFile: "compiler:Languages\German.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[Files]
Source: "{#AppExe}"; DestDir: "{app}"; DestName: "rmc-desktop.exe"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\rmc-desktop.exe"; AppUserModelID: "{#AppUserModelId}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\rmc-desktop.exe"; AppUserModelID: "{#AppUserModelId}"; Tasks: desktopicon

[Registry]
; Legt die App selbst an (Benachrichtigungen); beim Deinstallieren entfernen.
Root: HKCU; Subkey: "Software\Classes\AppUserModelId\{#AppUserModelId}"; Flags: dontcreatekey uninsdeletekey

[Run]
Filename: "{app}\rmc-desktop.exe"; Description: "{cm:LaunchProgram,{#AppName}}"; Flags: nowait postinstall skipifsilent
; Nach einem Update aus der App heraus (/RELAUNCH=1) wieder starten.
Filename: "{app}\rmc-desktop.exe"; Flags: nowait; Check: RelaunchRequested

[Code]
function RelaunchRequested: Boolean;
begin
  Result := ExpandConstant('{param:relaunch|0}') = '1';
end;
