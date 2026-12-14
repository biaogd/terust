[Setup]
AppId=dev.terust.desktop
AppName=Terust
AppVersion={#Version}
AppPublisher=Terust contributors
AppPublisherURL=https://github.com/biaogd/terust
DefaultDirName={localappdata}\Programs\Terust
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
DisableProgramGroupPage=yes
DisableDirPage=yes
CloseApplications=no
RestartApplications=no
UninstallDisplayIcon={app}\bin\terust.exe
SetupIconFile=..\dist\terust.ico
LicenseFile=..\LICENSE
OutputDir=..\dist\native
OutputBaseFilename=Terust-{#Version}-Windows-x64-Setup
Compression=lzma2
SolidCompression=yes

[Files]
Source: "..\dist\stage\bin\terust.exe"; DestDir: "{app}\bin"; Flags: ignoreversion
Source: "..\dist\stage\Resources\*"; DestDir: "{app}\Resources"; Flags: ignoreversion recursesubdirs

[Icons]
Name: "{userprograms}\Terust"; Filename: "{app}\bin\terust.exe"; WorkingDir: "{app}\bin"

[Run]
Filename: "{app}\bin\terust.exe"; Description: "Launch Terust"; Flags: postinstall nowait skipifsilent; Check: IsUpdate

[Code]
function IsUpdate: Boolean;
begin
  Result := ExpandConstant('{param:UPDATE|0}') = '1';
end;
