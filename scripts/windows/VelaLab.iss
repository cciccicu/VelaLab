#ifndef AppVersion
  #error Specify AppVersion via scripts/build-installer.ps1
#endif

[Setup]
AppId=icu.ccicc.velalab
AppName=VelaLab
AppVersion={#AppVersion}
AppPublisher=cciccicu
AppPublisherURL=https://github.com/cciccicu/VelaLab
VersionInfoVersion={#AppVersion}.0
VersionInfoDescription=VelaLab 安装程序
SourceDir=..\..
OutputDir=dist
OutputBaseFilename=VelaLab-{#AppVersion}-Windows-x64-Setup
DefaultDirName={localappdata}\Programs\VelaLab
DisableDirPage=no
DisableProgramGroupPage=yes
DisableWelcomePage=no
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
SetupIconFile=apps\desktop\src-tauri\icons\icon.ico
UninstallDisplayIcon={app}\VelaLab.ico
WizardStyle=modern dynamic
ChangesEnvironment=yes
Compression=lzma2/fast
SolidCompression=yes

[Languages]
Name: "chinese"; MessagesFile: "compiler:Languages\ChineseSimplified.isl"

[Messages]
WelcomeLabel1=安装 VelaLab
WelcomeLabel2=开发、构建和调试 Vela 快应用、表盘与 Canopus 模块。%n%n核心组件包含完整模拟器、命令行和自动化服务。可按需添加模拟器图形界面与编辑器扩展。设备固件在创建设备时获取。
FinishedLabel=VelaLab 已安装。请重新打开终端，已打开的编辑器请重新加载窗口。

[Types]
Name: "standard"; Description: "推荐安装"
Name: "minimal"; Description: "仅核心组件"
Name: "custom"; Description: "自定义安装"; Flags: iscustom

[Components]
Name: "core"; Description: "VelaLab 核心组件（含完整模拟器、命令行和自动化服务）"; Types: standard minimal custom; Flags: fixed
Name: "window"; Description: "模拟器图形界面（VelaLab Emulator UI）"; Types: standard
Name: "vscode"; Description: "Microsoft Visual Studio Code 扩展"; Types: standard; Check: HasEditor('vscode')
Name: "cursor"; Description: "Cursor 编辑器扩展"; Check: HasEditor('cursor')
Name: "qoder"; Description: "Qoder 编辑器扩展"; Check: HasEditor('qoder')

[Tasks]
Name: "path"; Description: "将 VelaLab 加入当前用户的命令搜索路径（PATH）"
Name: "desktopicon"; Description: "在桌面创建模拟器图形界面快捷方式"; Components: window; Flags: unchecked

[Files]
Source: "LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "apps\desktop\src-tauri\icons\icon.ico"; DestDir: "{app}"; DestName: "VelaLab.ico"; Flags: ignoreversion
Source: "bin\velalab.exe"; DestDir: "{app}\bin"; Flags: ignoreversion
Source: "bin\velalab-mcp.exe"; DestDir: "{app}\bin"; Flags: ignoreversion
Source: "bin\velalab-emulator-ui.exe"; DestDir: "{app}\bin"; Components: window; Flags: ignoreversion
Source: "libexec\canopus\*.face"; DestDir: "{app}\libexec\canopus"; Flags: ignoreversion
Source: "libexec\official\*.mjs"; DestDir: "{app}\libexec\official"; Flags: ignoreversion
Source: "libexec\official\inspector\*.mjs"; DestDir: "{app}\libexec\official\inspector"; Flags: ignoreversion
Source: "libexec\official\inspector\node_modules\*"; DestDir: "{app}\libexec\official\inspector\node_modules"; Flags: ignoreversion recursesubdirs
Source: "libexec\velalab-emulator.exe"; DestDir: "{app}\libexec"; Flags: ignoreversion
Source: "libexec\velalab-vscode.exe"; DestDir: "{app}\libexec"; Flags: ignoreversion
Source: "libexec\velalab-guest.elf"; DestDir: "{app}\libexec"; Flags: ignoreversion
Source: "libexec\qemu\qemu-system-arm.exe"; DestDir: "{app}\libexec\qemu"; Flags: ignoreversion
Source: "libexec\qemu\*.dll"; DestDir: "{app}\libexec\qemu"; Flags: ignoreversion
Source: "libexec\qemu\licenses\*"; DestDir: "{app}\licenses\qemu"; Flags: ignoreversion recursesubdirs
Source: "libexec\qemu\keymaps\en-us"; DestDir: "{app}\libexec\qemu\keymaps"; Flags: ignoreversion
Source: "apps\vscode\velalab-{#ExtensionVersion}.vsix"; DestDir: "{app}\extensions"; DestName: "velalab.vsix"; Components: vscode or cursor or qoder; Flags: ignoreversion
Source: "apps\vscode\README.md"; DestDir: "{app}\docs"; DestName: "VSCode.md"; Flags: ignoreversion
Source: "docs\CLI.md"; DestDir: "{app}\docs"; Flags: ignoreversion
Source: "docs\DESKTOP.md"; DestDir: "{app}\docs"; Components: window; Flags: ignoreversion

[Registry]
Root: HKCU; Subkey: "Software\VelaLab"; Flags: uninsdeletekeyifempty
Root: HKCU; Subkey: "Software\VelaLab"; ValueType: string; ValueName: "InstallRoot"; ValueData: "{app}"; Flags: uninsdeletevalue

[Icons]
Name: "{userprograms}\VelaLab\VelaLab 命令行"; Filename: "{cmd}"; Parameters: "/K """"{app}\bin\velalab.exe"""""; WorkingDir: "{userdocs}"; IconFilename: "{app}\VelaLab.ico"
Name: "{userprograms}\VelaLab\VelaLab Emulator UI"; Filename: "{app}\bin\velalab-emulator-ui.exe"; Components: window
Name: "{userdesktop}\VelaLab Emulator UI"; Filename: "{app}\bin\velalab-emulator-ui.exe"; Tasks: desktopicon; Components: window

[InstallDelete]
Type: files; Name: "{app}\bin\velalab-emulator-ui.exe"; Components: not window
Type: files; Name: "{app}\docs\DESKTOP.md"; Components: not window
Type: files; Name: "{userprograms}\VelaLab\VelaLab Emulator UI.lnk"; Components: not window
Type: files; Name: "{userdesktop}\VelaLab Emulator UI.lnk"; Tasks: not desktopicon
Type: files; Name: "{app}\extensions\velalab.vsix"; Components: not (vscode or cursor or qoder)

[Code]
const
  ProductKey = 'Software\VelaLab';

function FindEditor(const Kind: String): String;
var
  Relative, Candidate, Location: String;
begin
  Result := '';
  if Kind = 'vscode' then begin
    if RegQueryStringValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{771FD6B0-FA20-440A-A002-3B3BAC16DC50}_is1', 'InstallLocation', Location) then begin
      Candidate := AddBackslash(Location) + 'bin\code.cmd';
      if FileExists(Candidate) then begin
        Result := Candidate;
        Exit;
      end;
    end;
    Relative := 'Microsoft VS Code\bin\code.cmd';
  end else if Kind = 'cursor' then
    Relative := 'cursor\resources\app\bin\cursor.cmd'
  else
    Relative := 'Qoder CN IDE\bin\code.cmd';

  Candidate := ExpandConstant('{localappdata}\Programs\') + Relative;
  if not FileExists(Candidate) then Candidate := ExpandConstant('{commonpf64}\') + Relative;
  if FileExists(Candidate) then Result := Candidate;
end;

function HasEditor(const Kind: String): Boolean;
begin
  Result := FindEditor(Kind) <> '';
end;

procedure UpdateExtension(const Kind: String; Install: Boolean);
var
  Editor, Params, Key, Previous: String;
  Status: Integer;
begin
  Key := 'Editor_' + Kind;
  if Install then begin
    Editor := FindEditor(Kind);
    Params := '--install-extension "' + ExpandConstant('{app}\extensions\velalab.vsix') + '" --force';
  end else begin
    if not RegQueryStringValue(HKCU, ProductKey, Key, Previous) then Exit;
    Editor := FindEditor(Kind);
    if Editor <> Previous then begin
      RegDeleteValue(HKCU, ProductKey, Key);
      Exit;
    end;
    Params := '--uninstall-extension cciccicu.velalab';
  end;
  Log(Editor + ' ' + Params);
  if (Editor = '') or not Exec(ExpandConstant('{cmd}'), '/D /S /C ""' + Editor + '" ' + Params + '"', '', SW_HIDE, ewWaitUntilTerminated, Status) or (Status <> 0) then begin
    if Install then RaiseException('编辑器扩展安装失败，请查看安装日志。' + #13#10 + Editor);
    Log('无法移除扩展 ' + Editor);
    Exit;
  end;
  if Install then RegWriteStringValue(HKCU, ProductKey, Key, Editor)
  else RegDeleteValue(HKCU, ProductKey, Key);
end;

procedure UpdatePath(Enable: Boolean);
var
  Value, Bin, Added: String;
  Index: Integer;
begin
  if not Enable and not RegValueExists(HKCU, ProductKey, 'AddedPath') then Exit;
  RegQueryStringValue(HKCU, 'Environment', 'Path', Value);
  Bin := ExpandConstant('{app}\bin');
  if RegQueryStringValue(HKCU, ProductKey, 'AddedPath', Added) then begin
    if Enable and (CompareText(Bin, Added) = 0) and
       (Pos(';' + Lowercase(Added) + ';', ';' + Lowercase(Value) + ';') > 0) then Exit;
    Index := Pos(';' + Lowercase(Added) + ';', ';' + Lowercase(Value) + ';');
    if Index > 0 then begin
      Delete(Value, Index, Length(Added) + 1);
      if (Index > Length(Value)) and (Index > 1) then Delete(Value, Index-1, 1);
    end;
    RegDeleteValue(HKCU, ProductKey, 'AddedPath');
  end;
  if Enable and (Pos(';' + Lowercase(Bin) + ';', ';' + Lowercase(Value) + ';') = 0) then begin
    if (Value <> '') and (Value[Length(Value)] <> ';') then Value := Value + ';';
    Value := Value + Bin;
    RegWriteStringValue(HKCU, ProductKey, 'AddedPath', Bin);
  end;
  if not RegWriteExpandStringValue(HKCU, 'Environment', 'Path', Value) then
    RaiseException('无法更新当前用户的命令搜索路径。');
end;

procedure CurStepChanged(Step: TSetupStep);
begin
  if Step = ssPostInstall then begin
    UpdatePath(WizardIsTaskSelected('path'));
    UpdateExtension('vscode', WizardIsComponentSelected('vscode'));
    UpdateExtension('cursor', WizardIsComponentSelected('cursor'));
    UpdateExtension('qoder', WizardIsComponentSelected('qoder'));
  end;
end;

procedure CurUninstallStepChanged(Step: TUninstallStep);
begin
  if Step = usUninstall then begin
    UpdateExtension('vscode', False);
    UpdateExtension('cursor', False);
    UpdateExtension('qoder', False);
    UpdatePath(False);
  end;
end;
