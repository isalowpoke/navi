; Navi: instalador para Windows con Inno Setup 6.
; Lo normal es compilarlo con scripts\release.ps1, que pasa /DAppVersion.
; Firma futura: SignTool=... (ver docs/RELEASE.md).

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif

[Setup]
AppId={{DDD9CAB8-1D50-4059-B0A4-7E8C9D290982}
AppName=Navi
AppVersion={#AppVersion}
AppPublisher=isalowpoke
DefaultDirName={localappdata}\Navi
DisableDirPage=yes
DisableProgramGroupPage=yes
DefaultGroupName=Navi
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\dist
OutputBaseFilename=Navi-Setup-{#AppVersion}
SetupIconFile=..\assets\navi.ico
UninstallDisplayIcon={app}\navi.ico
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
CloseApplications=no

[Languages]
Name: "spanish"; MessagesFile: "compiler:Languages\Spanish.isl"

[Tasks]
Name: "autostart"; Description: "Iniciar Navi con Windows"
Name: "desktopicon"; Description: "Crear acceso directo en el escritorio"; Flags: unchecked

[Files]
Source: "..\target\release\navi.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\assets\navi.ico"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\Navi"; Filename: "{app}\navi.exe"; IconFilename: "{app}\navi.ico"
Name: "{userprograms}\Desinstalar Navi"; Filename: "{uninstallexe}"
Name: "{userdesktop}\Navi"; Filename: "{app}\navi.exe"; IconFilename: "{app}\navi.ico"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "Navi"; ValueData: """{app}\navi.exe"""; Flags: uninsdeletevalue; Tasks: autostart

[Run]
Filename: "{app}\navi.exe"; Description: "Abrir Navi ahora"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
Type: filesandordirs; Name: "{app}"

[Code]
procedure KillNavi;
var
  R: Integer;
begin
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/f /im navi.exe', '', SW_HIDE, ewWaitUntilTerminated, R);
  Sleep(500);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  KillNavi;
  Result := '';
end;

function InitializeUninstall(): Boolean;
begin
  KillNavi;
  Result := True;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  ConfigDir: String;
begin
  if CurUninstallStep = usPostUninstall then
  begin
    ConfigDir := ExpandConstant('{userappdata}\navi');
    if DirExists(ConfigDir) and (not UninstallSilent) then
    begin
      if MsgBox('¿Borrar también tu configuración y estadísticas de Navi?' + #13#10 + ConfigDir,
                mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES then
        DelTree(ConfigDir, True, True, True);
    end;
  end;
end;
