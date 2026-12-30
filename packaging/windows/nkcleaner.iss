; Inno Setup script for NKCleaner. Run through scripts\package-windows.ps1,
; which passes AppVersion, SourceDir and OutputDir.

[Setup]
; Identifies the app for upgrades and uninstall. Never change it.
AppId={{B531D894-2C47-40F9-A699-5423F1942F37}
AppName=NKCleaner
AppVersion={#AppVersion}
AppPublisher=NKCleaner
DefaultDirName={autopf}\NKCleaner
DisableProgramGroupPage=yes
; Installs for the current user, without an administrator prompt.
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
CloseApplications=yes
SetupIconFile=..\..\app\windows\runner\resources\app_icon.ico
UninstallDisplayIcon={app}\nkcleaner.exe
UninstallDisplayName=NKCleaner
OutputDir={#OutputDir}
OutputBaseFilename=NKCleaner-{#AppVersion}-windows-x64-setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[InstallDelete]
; Assets of an older version that the new one no longer ships.
Type: filesandordirs; Name: "{app}\data\flutter_assets"

[Files]
Source: "{#SourceDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{autoprograms}\NKCleaner"; Filename: "{app}\nkcleaner.exe"
Name: "{autodesktop}\NKCleaner"; Filename: "{app}\nkcleaner.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\nkcleaner.exe"; Description: "{cm:LaunchProgram,NKCleaner}"; Flags: nowait postinstall skipifsilent

[Registry]
; Written by the app when the user lets it start at sign-in.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueName: "NKCleaner"; ValueType: none; Flags: dontcreatekey uninsdeletevalue

; The cleanup history in %APPDATA%\NKCleaner is kept on uninstall on purpose.

[Code]
// The app can run without a window, and then its files cannot be removed.
function InitializeUninstall(): Boolean;
begin
  Result := True;
  while Result and CheckForMutexes('NKCleaner-running') do
    Result := SuppressibleMsgBox('NKCleaner is still running. Right-click its icon in the notification area of the taskbar, choose Quit NKCleaner, then click OK.',
      mbError, MB_OKCANCEL, IDCANCEL) = IDOK;
end;
