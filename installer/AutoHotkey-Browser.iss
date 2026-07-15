#ifndef MyAppVersion
  #define MyAppVersion "1.1.1"
#endif

#define MyAppName "AutoHotkey-Browser"
#define MyAppPublisher "TAMARoosevelt"
#define MyAppExeName "AutoHotkey-Browser.exe"

[Setup]
AppId={{B23DE908-2C62-47DF-A40F-C8CB56B9B926}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppVerName={#MyAppName} {#MyAppVersion}
AppPublisher={#MyAppPublisher}
DefaultDirName={localappdata}\Programs\{#MyAppName}
DefaultGroupName={#MyAppName}
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
OutputDir=..\dist
OutputBaseFilename=AutoHotkey-Browser-Setup-{#MyAppVersion}
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
UninstallDisplayIcon={app}\{#MyAppExeName}
UninstallDisplayName={#MyAppName}
VersionInfoVersion={#MyAppVersion}
VersionInfoCompany={#MyAppPublisher}
VersionInfoDescription=Installer {#MyAppName}
VersionInfoProductName={#MyAppName}
LicenseFile=..\LICENSE
InfoAfterFile=INSTALL_COMPLETE.txt
CloseApplications=yes
RestartApplications=no

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "startup"; Description: "Jalankan AutoHotkey-Browser saat masuk ke Windows"; GroupDescription: "Opsi tambahan:"; Flags: checkedonce
Name: "desktopicon"; Description: "Buat shortcut di Desktop"; GroupDescription: "Opsi tambahan:"; Flags: unchecked

[Files]
Source: "..\artifacts\publish\AutoHotkey-Browser.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\Program.cs"; DestDir: "{app}\Source"; Flags: ignoreversion
Source: "..\AutoHotkey-Browser.csproj"; DestDir: "{app}\Source"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}\Source"; Flags: ignoreversion
Source: "..\CONTRIBUTING.md"; DestDir: "{app}\Source"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}\Source"; Flags: ignoreversion
Source: "..\build.ps1"; DestDir: "{app}\Source"; Flags: ignoreversion
Source: "..\docs\*"; DestDir: "{app}\Source\docs"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "AutoHotkey-Browser.iss"; DestDir: "{app}\Source\installer"; Flags: ignoreversion
Source: "INSTALL_COMPLETE.txt"; DestDir: "{app}\Source\installer"; Flags: ignoreversion

[Icons]
Name: "{group}\AutoHotkey-Browser"; Filename: "{app}\{#MyAppExeName}"
Name: "{group}\Source Code AutoHotkey-Browser"; Filename: "{app}\Source"
Name: "{group}\Uninstall AutoHotkey-Browser"; Filename: "{uninstallexe}"
Name: "{autodesktop}\AutoHotkey-Browser"; Filename: "{app}\{#MyAppExeName}"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "AutoHotkey-Browser"; ValueData: """{app}\{#MyAppExeName}"""; Tasks: startup; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueName: "BrowserWin"; Flags: deletevalue
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Uninstall\BrowserWin"; Flags: deletekey

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "Jalankan AutoHotkey-Browser"; Flags: nowait postinstall skipifsilent
Filename: "{app}\Source"; Description: "Buka folder source code untuk developer"; Flags: shellexec postinstall skipifsilent unchecked

[UninstallRun]
Filename: "{app}\{#MyAppExeName}"; Parameters: "--prepare-uninstall"; Flags: runhidden waituntilterminated skipifdoesntexist; RunOnceId: "PrepareAutoHotkeyBrowserUninstall"

[Code]
procedure InitializeWizard;
var
  FeaturePage: TOutputMsgMemoWizardPage;
begin
  FeaturePage := CreateOutputMsgMemoPage(
    wpWelcome,
    'Fitur yang akan dipasang',
    'Paket instalasi lengkap AutoHotkey-Browser',
    'Installer ini akan menyiapkan:',
    '- Aplikasi single-file yang sudah membawa .NET Runtime' + #13#10 +
    '- Shortcut Start Menu dan opsi shortcut Desktop' + #13#10 +
    '- Opsi berjalan otomatis saat masuk ke Windows' + #13#10 +
    '- Source code lengkap untuk dipelajari dan dikembangkan' + #13#10 +
    '- Uninstaller resmi di Control Panel dan Windows Settings'
  );
end;
