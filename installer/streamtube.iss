; Stream Tube installer (Inno Setup 6)
; Build:  ISCC.exe /DAppVersion=1.2.5 installer\streamtube.iss
; Needs a release build in target\release and libmpv-2.dll in third_party\mpv.

#ifndef AppVersion
  #define AppVersion "1.2.5"
#endif
#define AppName "Premium Tube"
#define AppExe "streamtube.exe"
#define Root ".."

[Setup]
AppId={{9A3E4C1B-7F2D-4E8A-B610-3C9E27A4F501}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher=lenhu27
AppPublisherURL=https://github.com/lenhu27/Stream-Tube-Desktop
AppSupportURL=https://github.com/lenhu27/Stream-Tube-Desktop/issues
AppUpdatesURL=https://github.com/lenhu27/Stream-Tube-Desktop/releases
; per-user install: no admin prompt, and the in-app updater can replace files
PrivilegesRequired=lowest
DefaultDirName={localappdata}\Programs\{#AppName}
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
DisableDirPage=auto
OutputDir={#Root}\dist
OutputBaseFilename=PremiumTube-{#AppVersion}-setup
SetupIconFile={#Root}\assets\streamtube.ico
UninstallDisplayIcon={app}\{#AppExe}
UninstallDisplayName={#AppName}
Uninstallable=not IsPortableUpdate
CreateUninstallRegKey=not IsPortableUpdate
LicenseFile={#Root}\LICENSE
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
CloseApplications=yes
RestartApplications=no

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "{#Root}\target\release\{#AppExe}"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Root}\third_party\mpv\libmpv-2.dll"; DestDir: "{app}"; Flags: ignoreversion
; Khronos Vulkan loader, used only when Windows has no vulkan-1.dll (see src/player/mpv.rs)
Source: "{#Root}\third_party\vulkan\vulkan-1.dll"; DestDir: "{app}\vulkan"; Flags: ignoreversion
Source: "{#Root}\third_party\vulkan\LICENSE.txt"; DestDir: "{app}\vulkan"; Flags: ignoreversion
Source: "{#Root}\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "{#Root}\README.md"; DestDir: "{app}"; Flags: ignoreversion; Check: IsPortableUpdate

[Icons]
; an update leaves working shortcuts alone: rewriting them put back the default icon in
; place of the accent colour's (see src/ui/app_icon.rs)
Name: "{group}\{#AppName}"; Filename: "{app}\{#AppExe}"; Check: NeedsShortcut('{group}\{#AppName}.lnk')
Name: "{group}\Uninstall {#AppName}"; Filename: "{uninstallexe}"; Check: not IsPortableUpdate
Name: "{userdesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; Tasks: desktopicon; Check: NeedsShortcut('{userdesktop}\{#AppName}.lnk')

[Registry]
; premiumtube:// links open the app
Root: HKCU; Subkey: "Software\Classes\premiumtube"; ValueType: string; ValueName: ""; ValueData: "URL:Premium Tube"; Flags: uninsdeletekey; Check: not IsPortableUpdate
Root: HKCU; Subkey: "Software\Classes\premiumtube"; ValueType: string; ValueName: "URL Protocol"; ValueData: ""; Check: not IsPortableUpdate
Root: HKCU; Subkey: "Software\Classes\premiumtube\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\{#AppExe},0"; Check: not IsPortableUpdate
Root: HKCU; Subkey: "Software\Classes\premiumtube\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExe}"" ""%1"""; Check: not IsPortableUpdate

[Run]
; also runs after a silent in-app update, so the app comes back by itself
Filename: "{app}\{#AppExe}"; Description: "{cm:LaunchProgram,{#AppName}}"; Flags: nowait postinstall runascurrentuser

[UninstallDelete]
Type: filesandordirs; Name: "{app}"

[Code]
function IsPortableUpdate: Boolean;
begin
  Result := ExpandConstant('{param:PORTABLEUPDATE|0}') = '1';
end;

function NeedsShortcut(Link: String): Boolean;
var
  Shell, Shortcut: Variant;
begin
  Result := not IsPortableUpdate;
  Link := ExpandConstant(Link);
  if not Result or not FileExists(Link) then
    Exit;
  try
    Shell := CreateOleObject('WScript.Shell');
    Shortcut := Shell.CreateShortcut(Link);
    Result := CompareText(Shortcut.TargetPath, ExpandConstant('{app}\{#AppExe}')) <> 0;
  except
    Result := True;
  end;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  AppDir: String;
begin
  Result := '';
  if not IsPortableUpdate then
    Exit;

  AppDir := AddBackslash(ExpandConstant('{app}'));
  if (ExpandConstant('{param:DIR|}') = '') or
     not FileExists(AppDir + '{#AppExe}') or
     not FileExists(AppDir + 'libmpv-2.dll') or
     (not FileExists(AppDir + 'streamtube.portable') and not FileExists(AppDir + 'README.md')) then
    Result := 'Select the folder containing your extracted Stream Tube portable copy.';
end;
