; Instalador do Lampião (Inno Setup 6)
#define AppVersion GetEnv("LAMPIAO_VERSION")
#if AppVersion == ""
  #define AppVersion "0.1.0"
#endif

[Setup]
AppId={{6B1E2F7A-3C44-4B8E-9C1D-5A2F0E9B7D31}
AppName=Lampião
AppVersion={#AppVersion}
AppPublisher=Lampião
DefaultDirName={localappdata}\Programs\Lampiao
DefaultGroupName=Lampião
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
OutputDir=..\dist-installer
OutputBaseFilename=Lampiao_{#AppVersion}_x64-setup
SetupIconFile=assets\icon.ico
UninstallDisplayIcon={app}\lampiao.exe
Compression=lzma2/ultra64
SolidCompression=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
ChangesAssociations=yes
WizardStyle=modern

[Languages]
Name: "pt"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"

[Tasks]
Name: "desktopicon"; Description: "Criar atalho na área de trabalho"; Flags: unchecked
Name: "assoc"; Description: "Mostrar o Lampião em ""Abrir com"" para vídeos"

[Files]
Source: "..\dist-lampiao\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{autoprograms}\Lampião"; Filename: "{app}\lampiao.exe"
Name: "{autodesktop}\Lampião"; Filename: "{app}\lampiao.exe"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Classes\Lampiao.Video"; ValueType: string; ValueName: ""; ValueData: "Vídeo"; Flags: uninsdeletekey; Tasks: assoc
Root: HKCU; Subkey: "Software\Classes\Lampiao.Video\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\lampiao.exe,0"; Tasks: assoc
Root: HKCU; Subkey: "Software\Classes\Lampiao.Video\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\lampiao.exe"" ""%1"""; Tasks: assoc
Root: HKCU; Subkey: "Software\Classes\Applications\lampiao.exe\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\lampiao.exe"" ""%1"""; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\.mkv\OpenWithProgids"; ValueType: string; ValueName: "Lampiao.Video"; ValueData: ""; Flags: uninsdeletevalue; Tasks: assoc
Root: HKCU; Subkey: "Software\Classes\.mp4\OpenWithProgids"; ValueType: string; ValueName: "Lampiao.Video"; ValueData: ""; Flags: uninsdeletevalue; Tasks: assoc
Root: HKCU; Subkey: "Software\Classes\.avi\OpenWithProgids"; ValueType: string; ValueName: "Lampiao.Video"; ValueData: ""; Flags: uninsdeletevalue; Tasks: assoc
Root: HKCU; Subkey: "Software\Classes\.webm\OpenWithProgids"; ValueType: string; ValueName: "Lampiao.Video"; ValueData: ""; Flags: uninsdeletevalue; Tasks: assoc
Root: HKCU; Subkey: "Software\Classes\.mov\OpenWithProgids"; ValueType: string; ValueName: "Lampiao.Video"; ValueData: ""; Flags: uninsdeletevalue; Tasks: assoc
Root: HKCU; Subkey: "Software\Classes\.m4v\OpenWithProgids"; ValueType: string; ValueName: "Lampiao.Video"; ValueData: ""; Flags: uninsdeletevalue; Tasks: assoc
Root: HKCU; Subkey: "Software\Classes\.ts\OpenWithProgids"; ValueType: string; ValueName: "Lampiao.Video"; ValueData: ""; Flags: uninsdeletevalue; Tasks: assoc
Root: HKCU; Subkey: "Software\Classes\.wmv\OpenWithProgids"; ValueType: string; ValueName: "Lampiao.Video"; ValueData: ""; Flags: uninsdeletevalue; Tasks: assoc

[Run]
Filename: "{app}\lampiao.exe"; Description: "Abrir o Lampião"; Flags: nowait postinstall skipifsilent
