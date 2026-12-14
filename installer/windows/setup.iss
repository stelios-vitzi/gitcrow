; GitCrow setup wizard for Inno Setup 6, built by `cargo xtask installer`.
; It asks whether to install just for you (%LOCALAPPDATA%\Programs\GitCrow, no
; administrator rights) or for all users (%ProgramFiles%\GitCrow).
;
; Silent: gitcrow-<version>-windows-x64-setup.exe /VERYSILENT /CURRENTUSER  (or /ALLUSERS)
; The built-in updater adds /RELAUNCH=1 to open GitCrow again afterwards.

[Setup]
AppId={{{#AppGuid}}
AppName={#ProductName}
AppVersion={#AppVersion}
AppVerName={#ProductName} {#AppVersion}
AppPublisher={#Publisher}
AppPublisherURL=https://github.com/stelios-vitzi/gitcrow
VersionInfoVersion={#NumericVersion}
VersionInfoDescription={#ProductName} Setup
LicenseFile={#LicensePath}
DefaultDirName={autopf}\{#ProductName}
DisableProgramGroupPage=yes
PrivilegesRequired={#Privileges}
PrivilegesRequiredOverridesAllowed=dialog commandline
UsePreviousPrivileges=no
ArchitecturesAllowed={#Architecture}
ArchitecturesInstallIn64BitMode={#Architecture}
WizardStyle=modern
SetupIconFile={#IconPath}
UninstallDisplayIcon={app}\{#BinaryName}
OutputDir={#OutputDir}
OutputBaseFilename={#OutputName}
Compression=lzma2
SolidCompression=yes
CloseApplications=yes
RestartApplications=no

[Tasks]
Name: "desktopicon"; Description: "Create a &desktop shortcut"; Flags: unchecked

[Files]
Source: "{#BinaryPath}"; DestDir: "{app}"; DestName: "{#BinaryName}"; Flags: ignoreversion
Source: "{#LicensePath}"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "{#FontLicensePath}"; DestDir: "{app}"; DestName: "OFL.txt"; Flags: ignoreversion
; Tells the built-in updater to update through a new setup, for the same users.
Source: "{#MarkerDir}\setup-user"; DestDir: "{app}"; DestName: "install-source"; Flags: ignoreversion; Check: not IsAdminInstallMode
Source: "{#MarkerDir}\setup-system"; DestDir: "{app}"; DestName: "install-source"; Flags: ignoreversion; Check: IsAdminInstallMode

[Icons]
Name: "{autoprograms}\{#ProductName}"; Filename: "{app}\{#BinaryName}"
Name: "{autodesktop}\{#ProductName}"; Filename: "{app}\{#BinaryName}"; Tasks: desktopicon

[Registry]
; "Open in GitCrow", which the app adds from Preferences, goes away with it.
Root: HKA; Subkey: "Software\Classes\Directory\shell\{#ProductName}"; Flags: dontcreatekey uninsdeletekey
Root: HKA; Subkey: "Software\Classes\Directory\Background\shell\{#ProductName}"; Flags: dontcreatekey uninsdeletekey


[Run]
Filename: "{app}\{#BinaryName}"; Description: "Open {#ProductName}"; Flags: nowait postinstall skipifsilent
Filename: "{app}\{#BinaryName}"; Flags: nowait runasoriginaluser; Check: Relaunch

[Code]
function Relaunch: Boolean;
begin
  Result := ExpandConstant('{param:RELAUNCH|0}') = '1';
end;
