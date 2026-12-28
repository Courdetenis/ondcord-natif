; Installeur Windows d'OndCord, pour la personne seule, sans droits d'administrateur.
; usage : iscc /DVersion=0.5.0 /DProgramme=<dossier de OndCord.exe> /O<sortie> ondcord.iss
; Inno Setup 6.7, déjà présent sur windows-latest.

; Le même identifiant que dans crates/capture-windows/src/notifications.rs.
#define Identifiant "fr.ondcord.OndCord"

[Setup]
; Ne jamais changer : Windows y reconnaît une version déjà installée.
AppId={#Identifiant}
AppName=OndCord
AppVersion={#Version}
AppVerName=OndCord {#Version}
AppPublisher=OndCord
VersionInfoVersion={#Version}
PrivilegesRequired=lowest
DefaultDirName={localappdata}\Programs\OndCord
DisableProgramGroupPage=yes
DisableDirPage=auto
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.22000
SetupIconFile=ondcord.ico
UninstallDisplayIcon={app}\OndCord.exe
UninstallDisplayName=OndCord
OutputBaseFilename=OndCord-Installeur
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
; Ferme OndCord avant de le remplacer.
CloseApplications=force
RestartApplications=no

[Languages]
Name: "francais"; MessagesFile: "compiler:Languages\French.isl"

[Files]
Source: "{#Programme}\OndCord.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
; Le nom et l'identifiant attendus par notifications.rs, qui laisse alors ce raccourci tranquille.
Name: "{userprograms}\OndCord"; Filename: "{app}\OndCord.exe"; WorkingDir: "{app}"; AppUserModelID: "{#Identifiant}"

[Registry]
Root: HKCU; Subkey: "Software\Classes\AppUserModelId\{#Identifiant}"; ValueType: string; ValueName: "DisplayName"; ValueData: "OndCord"; Flags: uninsdeletekey

[Run]
Filename: "{app}\OndCord.exe"; Description: "{cm:LaunchProgram,OndCord}"; Flags: nowait postinstall skipifsilent

[UninstallRun]
; Windows refuse d'effacer un programme ouvert : le fermer, puis lui laisser deux secondes pour finir.
Filename: "{cmd}"; Parameters: "/C taskkill /F /IM OndCord.exe && ping -n 3 127.0.0.1 >nul"; Flags: runhidden; RunOnceId: "Fermer"

; Les réglages et le cache (%APPDATA%\ondcord, %LOCALAPPDATA%\ondcord) restent après la désinstallation.
