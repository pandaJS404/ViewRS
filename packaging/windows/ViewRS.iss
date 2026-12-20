#ifndef MyAppVersion
  #define MyAppVersion "0.2.14"
#endif

[Setup]
AppId={{9F4C2A6E-7B31-4E5B-9A28-5C1D0E4B8A14}
AppName=ViewRS
AppVersion={#MyAppVersion}
AppVerName=ViewRS {#MyAppVersion}
AppPublisher=ViewRS Contributors
AppPublisherURL=https://github.com/pandaJS404/ViewRS
AppSupportURL=https://github.com/pandaJS404/ViewRS/issues
AppUpdatesURL=https://github.com/pandaJS404/ViewRS/releases
DefaultDirName={autopf}\ViewRS
DefaultGroupName=ViewRS
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
OutputDir=..\..\dist
OutputBaseFilename=ViewRS-v{#MyAppVersion}-windows-x64-setup
SetupIconFile=..\..\assets\icon.ico
UninstallDisplayIcon={app}\viewrs.exe
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
LicenseFile=..\..\LICENSE

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"
Name: "associate"; Description: "Register ViewRS in Windows 'Open with' menu for image files"; GroupDescription: "File associations:"

[Files]
Source: "..\..\target\release\viewrs.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\README.en.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\README.ja.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\THIRD_PARTY_NOTICES.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\ViewRS"; Filename: "{app}\viewrs.exe"
Name: "{autodesktop}\ViewRS"; Filename: "{app}\viewrs.exe"; Tasks: desktopicon

[Registry]
; App Paths so users can run `viewrs.exe` from Run dialog
Root: HKA; Subkey: "Software\Microsoft\Windows\CurrentVersion\App Paths\viewrs.exe"; ValueType: string; ValueName: ""; ValueData: "{app}\viewrs.exe"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Microsoft\Windows\CurrentVersion\App Paths\viewrs.exe"; ValueType: string; ValueName: "Path"; ValueData: "{app}"

; Open With registration (non-intrusive: does not hijack user defaults)
Root: HKA; Subkey: "Software\Classes\Applications\viewrs.exe"; ValueType: string; ValueName: "FriendlyAppName"; ValueData: "ViewRS"; Flags: uninsdeletekey; Tasks: associate
Root: HKA; Subkey: "Software\Classes\Applications\viewrs.exe\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\viewrs.exe"" ""%1"""; Tasks: associate
Root: HKA; Subkey: "Software\Classes\Applications\viewrs.exe\SupportedTypes"; ValueType: string; ValueName: ".jpg"; ValueData: ""; Tasks: associate
Root: HKA; Subkey: "Software\Classes\Applications\viewrs.exe\SupportedTypes"; ValueType: string; ValueName: ".jpeg"; ValueData: ""; Tasks: associate
Root: HKA; Subkey: "Software\Classes\Applications\viewrs.exe\SupportedTypes"; ValueType: string; ValueName: ".png"; ValueData: ""; Tasks: associate
Root: HKA; Subkey: "Software\Classes\Applications\viewrs.exe\SupportedTypes"; ValueType: string; ValueName: ".webp"; ValueData: ""; Tasks: associate
Root: HKA; Subkey: "Software\Classes\Applications\viewrs.exe\SupportedTypes"; ValueType: string; ValueName: ".gif"; ValueData: ""; Tasks: associate
Root: HKA; Subkey: "Software\Classes\Applications\viewrs.exe\SupportedTypes"; ValueType: string; ValueName: ".bmp"; ValueData: ""; Tasks: associate
Root: HKA; Subkey: "Software\Classes\Applications\viewrs.exe\SupportedTypes"; ValueType: string; ValueName: ".tif"; ValueData: ""; Tasks: associate
Root: HKA; Subkey: "Software\Classes\Applications\viewrs.exe\SupportedTypes"; ValueType: string; ValueName: ".tiff"; ValueData: ""; Tasks: associate
Root: HKA; Subkey: "Software\Classes\Applications\viewrs.exe\SupportedTypes"; ValueType: string; ValueName: ".ico"; ValueData: ""; Tasks: associate
Root: HKA; Subkey: "Software\Classes\Applications\viewrs.exe\SupportedTypes"; ValueType: string; ValueName: ".qoi"; ValueData: ""; Tasks: associate
Root: HKA; Subkey: "Software\Classes\Applications\viewrs.exe\SupportedTypes"; ValueType: string; ValueName: ".tga"; ValueData: ""; Tasks: associate

[Run]
Filename: "{app}\viewrs.exe"; Description: "{cm:LaunchProgram,ViewRS}"; Flags: nowait postinstall skipifsilent
