; Inno Setup 6 installer script for Nufolio - EPUB Metadata & Cover Editor (Windows 11 / 10 x64)
; Build via: scripts\build-windows.ps1 (passes /DAppVersion and /DExePath)

#ifndef AppVersion
  #define AppVersion "0.2.0"
#endif
#ifndef NumericVersion
  #define NumericVersion AppVersion
#endif
#ifndef ExePath
  #define ExePath "..\..\target\x86_64-pc-windows-msvc\release\nufolio-epub-editor.exe"
#endif

#define AppName "Nufolio - EPUB Metadata & Cover Editor"
#define AppShortName "Nufolio"
#define AppPublisher "RustedNewfie"
#define AppURL "https://RustedNewfie.github.io"
#define AppExeName "nufolio-epub-editor.exe"

[Setup]
AppId={{8C7E2F1A-3B4D-4910-A6E5-21B9C0D4E78F}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher={#AppPublisher}
AppPublisherURL={#AppURL}
AppSupportURL={#AppURL}
AppUpdatesURL=https://github.com/RustedNewfie/Nufolio/releases
VersionInfoVersion={#NumericVersion}.0
VersionInfoProductName={#AppName}
VersionInfoDescription={#AppName} Installer
VersionInfoCompany={#AppPublisher}
DefaultDirName={autopf}\{#AppShortName}
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\..\dist
OutputBaseFilename=Nufolio-{#AppVersion}-windows-x64-setup
SetupIconFile=..\..\assets\icon.ico
UninstallDisplayIcon={app}\{#AppExeName}
UninstallDisplayName={#AppName}
LicenseFile=..\..\LICENSE
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Files]
Source: "{#ExePath}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\USER_GUIDE.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#AppShortName}"; Filename: "{app}\{#AppExeName}"
Name: "{autodesktop}\{#AppShortName}"; Filename: "{app}\{#AppExeName}"; Tasks: desktopicon

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; GroupDescription: "Additional icons:"; Flags: unchecked
Name: "fileassoc"; Description: "Register {#AppShortName} in the ""Open With"" menu for EPUB files"; GroupDescription: "File association:"

[Run]
Filename: "{app}\{#AppExeName}"; Description: "Launch {#AppShortName}"; Flags: nowait postinstall skipifsilent

; File association: ProgID + OpenWithProgids + Capabilities so Explorer
; offers Nufolio in "Open With" and Windows Settings > Default apps.
; The .epub default handler is deliberately NOT changed.
; HKA follows the install mode (per-user HKCU / per-machine HKLM).
[Registry]
Root: HKA; Subkey: "Software\Classes\Nufolio.EPUB"; ValueType: string; ValueName: ""; ValueData: "EPUB publication"; Flags: uninsdeletekey; Tasks: fileassoc
Root: HKA; Subkey: "Software\Classes\Nufolio.EPUB\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\{#AppExeName},0"; Tasks: fileassoc
Root: HKA; Subkey: "Software\Classes\Nufolio.EPUB\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExeName}"" ""%1"""; Tasks: fileassoc
Root: HKA; Subkey: "Software\Classes\.epub\OpenWithProgids"; ValueType: string; ValueName: "Nufolio.EPUB"; ValueData: ""; Flags: uninsdeletevalue; Tasks: fileassoc
Root: HKA; Subkey: "Software\{#AppShortName}\Capabilities"; ValueType: string; ValueName: "ApplicationName"; ValueData: "{#AppShortName}"; Flags: uninsdeletekey; Tasks: fileassoc
Root: HKA; Subkey: "Software\{#AppShortName}\Capabilities"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "EPUB Metadata & Cover Editor"; Tasks: fileassoc
Root: HKA; Subkey: "Software\{#AppShortName}\Capabilities\FileAssociations"; ValueType: string; ValueName: ".epub"; ValueData: "Nufolio.EPUB"; Tasks: fileassoc
Root: HKA; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "{#AppShortName}"; ValueData: "Software\{#AppShortName}\Capabilities"; Flags: uninsdeletevalue; Tasks: fileassoc
