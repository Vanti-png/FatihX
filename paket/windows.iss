; FatihX kurulumu: ISCC /DSurum=2.0.0 paket\windows.iss
[Setup]
AppId=FatihX2
AppName=FatihX
AppVersion={#Surum}
AppPublisher=Vanti-png
AppPublisherURL=https://github.com/Vanti-png/FatihX
DefaultDirName={autopf}\FatihX
DisableProgramGroupPage=yes
; Yönetici parolası olmayan okul bilgisayarlarında yalnızca o kullanıcı için kurulur.
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
AppMutex=FatihX-tek-kopya
LicenseFile=..\LICENSE
SetupIconFile=..\assets\icon.ico
UninstallDisplayIcon={app}\FatihX.exe
OutputDir=..\dist
OutputBaseFilename=FatihX-Kurulum-{#Surum}
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern

[Languages]
Name: "tr"; MessagesFile: "compiler:Languages\Turkish.isl"

[Tasks]
Name: "masaustu"; Description: "{cm:CreateDesktopIcon}"
Name: "acilis"; Description: "Bilgisayar açılınca FatihX’i başlat"; Flags: unchecked

[Files]
Source: "..\target\x86_64-pc-windows-msvc\release\fatihx.exe"; DestDir: "{app}"; DestName: "FatihX.exe"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "..\THIRD-PARTY.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\LISANSLAR.html"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\FatihX"; Filename: "{app}\FatihX.exe"
Name: "{autodesktop}\FatihX"; Filename: "{app}\FatihX.exe"; Tasks: masaustu
Name: "{userstartup}\FatihX"; Filename: "{app}\FatihX.exe"; Tasks: acilis

[Run]
Filename: "{app}\FatihX.exe"; Description: "{cm:LaunchProgram,FatihX}"; Flags: nowait postinstall skipifsilent
; Programın içinden güncellenince yeni sürüm kendiliğinden açılır.
Filename: "{app}\FatihX.exe"; Flags: nowait runasoriginaluser; Check: Guncelleme

[Code]
function Guncelleme: Boolean;
begin
  Result := ExpandConstant('{param:guncelle|0}') = '1';
end;
