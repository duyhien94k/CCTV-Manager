; Inno Setup 6 Installer Script for CCTV Manager (GNU GPLv3 Open Source)
; Features an optional customer checkbox for Local AI Plugin (YOLOX Nano DirectML + MediaPipe Pose 33)
; Only downloads & installs the Local AI component if the user explicitly checks the box!

#define MyAppName "CCTV Manager"
#define MyAppVersion "2.1.5"
#define MyAppPublisher "duyhien94k@gmail.com"
#define MyAppExeName "CCTV-Manager.exe"

[Setup]
AppId={{8D6B4F92-21A4-4C93-A1E7-5C9023F84B10}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppPublisher={#MyAppPublisher}
DefaultDirName={localappdata}\CCTV-Manager
DefaultGroupName={#MyAppName}
LicenseFile=..\LICENSE
OutputDir=..\dist-installer
OutputBaseFilename=CCTV-Manager-Setup-{#MyAppVersion}
SetupIconFile=..\src-tauri\icons\icon.ico
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
PrivilegesRequired=lowest

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Types]
Name: "standard"; Description: "Cài đặt tiêu chuẩn (Nhẹ — Không kèm AI Cục bộ)"
Name: "full"; Description: "Cài đặt đầy đủ (Kèm Plugin AI Cục bộ YOLOX + Pose)"
Name: "custom"; Description: "Tùy chỉnh thành phần cài đặt"; Flags: iscustom

[Components]
Name: "core"; Description: "CCTV Manager Core (Bắt buộc — Tauri v2 + Rust)"; Types: standard full custom; Flags: fixed
Name: "media"; Description: "Công cụ Media (go2rtc + FFmpeg — tải tự động nếu chưa có)"; Types: standard full custom
Name: "local_ai"; Description: "Plugin AI Cục bộ (YOLOX Nano GPU DirectML + MediaPipe Pose 33 khớp — tải về khi chọn)"; Types: full

[Tasks]
Name: "desktopicon"; Description: "Tạo biểu tượng ngoài màn hình nền (Desktop)"; GroupDescription: "Tùy chọn bổ sung:"
Name: "autostart"; Description: "Khởi động CCTV Manager cùng Windows (chạy ẩn khay hệ thống)"; GroupDescription: "Tùy chọn bổ sung:"; Flags: unchecked

[Files]
Source: "..\src-tauri\target\release\cctv-super-tauri.exe"; DestDir: "{app}"; DestName: "{#MyAppExeName}"; Components: core; Flags: ignoreversion
Source: "..\src-tauri\target\release\WebView2Loader.dll"; DestDir: "{app}"; DestName: "WebView2Loader.dll"; Components: core; Flags: ignoreversion skipifsourcedoesntexist
Source: "..\src-tauri\target\release\cctv-driver-worker.exe"; DestDir: "{app}\bin"; DestName: "cctv-driver-worker.exe"; Components: core; Flags: ignoreversion
Source: "..\src-tauri\icons\icon.ico"; DestDir: "{app}"; DestName: "icon.ico"; Components: core; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Components: core; Flags: ignoreversion
Source: "install_local_ai.ps1"; DestDir: "{app}\scripts"; Components: local_ai; Flags: ignoreversion
Source: "install_media_tools.ps1"; DestDir: "{app}\scripts"; Components: media; Flags: ignoreversion

[Icons]
Name: "{group}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; IconFilename: "{app}\icon.ico"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; IconFilename: "{app}\icon.ico"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "CCTVManager"; ValueData: """{app}\{#MyAppExeName}"" --autostart"; Flags: uninsdeletevalue; Tasks: autostart

[Run]
; Only runs if customer checked "media"
Filename: "powershell.exe"; Parameters: "-ExecutionPolicy Bypass -WindowStyle Hidden -File ""{app}\scripts\install_media_tools.ps1"" -TargetDir ""{app}\bin"""; StatusMsg: "Đang tải công cụ Media (go2rtc / FFmpeg)..."; Components: media; Flags: runhidden waituntilterminated
; Only runs if customer explicitly checked "local_ai"
Filename: "powershell.exe"; Parameters: "-ExecutionPolicy Bypass -File ""{app}\scripts\install_local_ai.ps1"""; StatusMsg: "Đang tải và cài đặt Plugin AI Cục bộ (YOLOX Nano DirectML + MediaPipe Pose 33 khớp)..."; Components: local_ai; Flags: waituntilterminated
Filename: "{app}\{#MyAppExeName}"; Description: "Khởi chạy {#MyAppName} ngay bây giờ"; Flags: nowait postinstall skipifsilent
