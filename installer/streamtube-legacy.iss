; Package the payload prepared by tools/prepare-windows-legacy.ps1.
#ifndef AppVersion
  #define AppVersion "1.0.3"
#endif
#define AppName "Stream Tube Legacy"
#define AppExe "streamtube.exe"
#define Root ".."
#define Payload Root + "\dist\windows-legacy-x64"
#define MpvArchive "mpv-dev-x86_64-20230917-git-181eddc.7z"
#define MpvSHA256 "75a3640e8baced01da3d6222520e1f5e96c074266c2b2b9c080db5f5e6305b2f"

[Setup]
AppId={{E858CDF8-063A-479F-8C84-17E9CE6C6F7E}
AppName={#AppName}
AppVersion={#AppVersion}
AppPublisher=FeraVolt
AppPublisherURL=https://github.com/feravolt/Stream-Tube-Desktop
PrivilegesRequired=lowest
DefaultDirName={localappdata}\Programs\{#AppName}
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
OutputDir={#Root}\dist
#ifdef FetchMpv
OutputBaseFilename=StreamTube-{#AppVersion}-windows-legacy-x64-online-setup
ArchiveExtraction=enhanced/nopassword
#else
OutputBaseFilename=StreamTube-{#AppVersion}-windows-legacy-x64-setup
#endif
SetupIconFile={#Root}\assets\streamtube.ico
UninstallDisplayIcon={app}\{#AppExe}
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64os
ArchitecturesInstallIn64BitMode=x64os
MinVersion=6.1sp1
CloseApplications=yes
RestartApplications=no

[Files]
Source: "{#Payload}\{#AppExe}"; DestDir: "{app}"; Flags: ignoreversion
#ifdef FetchMpv
Source: "{tmp}\mpv\libmpv-2.dll"; DestDir: "{app}"; Flags: external ignoreversion; ExternalSize: 99861006
#else
Source: "{#Payload}\libmpv-2.dll"; DestDir: "{app}"; Flags: ignoreversion
#endif
Source: "{#Root}\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "{#Root}\vendor\gpui-pre-windows\LICENSE-APACHE"; DestDir: "{app}"; DestName: "LICENSE-GPUI.txt"; Flags: ignoreversion
Source: "{#Root}\vendor\gpui-pre-windows\NOTICE"; DestDir: "{app}"; DestName: "NOTICE-GPUI.txt"; Flags: ignoreversion

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Icons]
Name: "{group}\{#AppName}"; Filename: "{app}\{#AppExe}"; WorkingDir: "{app}"
Name: "{userdesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; WorkingDir: "{app}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#AppExe}"; Description: "{cm:LaunchProgram,{#AppName}}"; Flags: nowait postinstall skipifsilent unchecked

#ifdef FetchMpv
[Code]
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Archive, ExtractDir: String;
  Page: TDownloadWizardPage;
begin
  Result := '';
  Archive := ExpandConstant('{src}\{#MpvArchive}');
  ExtractDir := ExpandConstant('{tmp}\mpv');
  try
    if not FileExists(Archive) then begin
      Page := CreateDownloadPage('Downloading libmpv', 'Getting the legacy video engine from SourceForge.', nil);
      Page.Add('https://downloads.sourceforge.net/project/mpv-player-windows/libmpv/{#MpvArchive}', '{#MpvArchive}', '{#MpvSHA256}');
      Page.Show;
      try
        Page.Download;
      finally
        Page.Hide;
      end;
      Archive := ExpandConstant('{tmp}\{#MpvArchive}');
    end;
    if CompareText(GetSHA256OfFile(Archive), '{#MpvSHA256}') <> 0 then
      RaiseException('The libmpv archive has an unexpected SHA-256 checksum.');
    ForceDirectories(ExtractDir);
    ExtractArchive(Archive, ExtractDir, '', True, nil);
    if not FileExists(ExtractDir + '\libmpv-2.dll') then
      RaiseException('The archive did not contain libmpv-2.dll.');
  except
    Result := GetExceptionMessage + #13#10 +
      'If the download fails, save {#MpvArchive} from SourceForge next to Setup and try again.';
  end;
end;
#endif