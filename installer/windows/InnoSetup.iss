#define MyAppName "LAN Mapper"
#define MyAppVersion "1.0.0"
#define MyAppPublisher "Your Company"
#define MyAppExeName "lan-mapper.exe"
#define MyAppURL "https://example.com"

[Setup]
AppId={{8F3D2A5E-1B4C-4E7A-9D2F-6A1C5B3E9D12}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppPublisher={#MyAppPublisher}
AppPublisherURL={#MyAppURL}
AppSupportURL={#MyAppURL}
AppUpdatesURL={#MyAppURL}

DefaultDirName={autopf}\{#MyAppName}
DefaultGroupName={#MyAppName}

; Пользователь может выбрать папку установки
DisableDirPage=no

; Пользователь может выбрать группу в Пуск
DisableProgramGroupPage=no

PrivilegesRequired=admin
OutputDir=dist
OutputBaseFilename=LAN-Mapper-Setup-{#MyAppVersion}

Compression=lzma2
SolidCompression=yes
WizardStyle=modern
SetupLogging=yes

; Стандартная деинсталляция через Windows
UninstallDisplayIcon={app}\{#MyAppExeName}

ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible

VersionInfoVersion={#MyAppVersion}.0
VersionInfoProductName={#MyAppName}
VersionInfoPublisher={#MyAppPublisher}
VersionInfoDescription=LAN network mapper and switch port finder

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "Create a &desktop icon"; GroupDescription: "Additional icons:"; Flags: checkedonce
Name: "launch"; Description: "Launch {#MyAppName} after installation"; GroupDescription: "Post-installation:"; Flags: unchecked

[Files]
Source: "target\release\{#MyAppExeName}"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"
Name: "{group}\Uninstall {#MyAppName}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "Launch {#MyAppName}"; Flags: nowait postinstall skipifsilent; Tasks: launch

[UninstallDelete]
; Не удаляем пользовательские данные по умолчанию
; Type: filesandordirs; Name: "{app}"
