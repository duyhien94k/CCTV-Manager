//! Cross-platform OS helpers for Windows, Linux, and macOS.
//! Keeps all platform-specific code cleanly isolated behind `#[cfg(target_os = ...)]`.

use std::path::{Path, PathBuf};
use std::process::Command;

/// Suppresses console flash window when spawning child processes on Windows; no-op on Unix.
pub fn apply_no_window(cmd: &mut Command) -> &mut Command {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

/// Returns the platform binary filename (`name.exe` on Windows, `name` on Linux/macOS).
pub fn bin_name(base: &str) -> String {
    let stem = base.strip_suffix(".exe").unwrap_or(base);
    #[cfg(target_os = "windows")]
    {
        format!("{stem}.exe")
    }
    #[cfg(not(target_os = "windows"))]
    {
        stem.to_string()
    }
}

/// Returns normalized OS + architecture tag (e.g. `windows-x64`, `linux-x64`, `macos-arm64`).
pub fn os_arch_tag() -> String {
    let os = match std::env::consts::OS {
        "windows" => "windows",
        "macos" => "macos",
        _ => "linux",
    };
    let arch = match std::env::consts::ARCH {
        "aarch64" => "arm64",
        "x86" => "x86",
        _ => "x64",
    };
    format!("{os}-{arch}")
}

/// Returns the official AlexxIT/go2rtc release asset name and archive type ("zip" | "tar.gz" | "raw").
pub fn go2rtc_release_asset() -> (&'static str, &'static str) {
    #[cfg(all(target_os = "windows", target_arch = "aarch64"))]
    {
        return ("go2rtc_win_arm64.zip", "zip");
    }
    #[cfg(target_os = "windows")]
    {
        return ("go2rtc_win64.zip", "zip");
    }
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        return ("go2rtc_darwin_arm64.tar.gz", "tar.gz");
    }
    #[cfg(target_os = "macos")]
    {
        return ("go2rtc_darwin_amd64.tar.gz", "tar.gz");
    }
    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    {
        return ("go2rtc_linux_arm64", "raw");
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        ("go2rtc_linux_amd64", "raw")
    }
}

/// Marks a file executable (`chmod +x`) on Linux/macOS; no-op on Windows.
pub fn ensure_executable(_path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = std::fs::metadata(_path) {
            let mut perms = meta.permissions();
            perms.set_mode(perms.mode() | 0o755);
            let _ = std::fs::set_permissions(_path, perms);
        }
    }
}

/// Opens a local folder in the OS file manager (Explorer / Finder / xdg-open).
pub fn open_folder(dir: &Path) {
    #[cfg(target_os = "windows")]
    {
        let _ = Command::new("explorer").arg(dir).spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("open").arg(dir).spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = Command::new("xdg-open").arg(dir).spawn();
    }
}

/// Opens an external URL in the user's default browser.
pub fn open_url(url: &str) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        let mut cmd = Command::new("rundll32.exe");
        cmd.args(["url.dll,FileProtocolHandler", url]);
        apply_no_window(&mut cmd);
        cmd.spawn().map_err(|e| e.to_string())?;
        return Ok(());
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg(url)
            .spawn()
            .map_err(|e| e.to_string())?;
        return Ok(());
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        Command::new("xdg-open")
            .arg(url)
            .spawn()
            .map_err(|e| e.to_string())?;
        return Ok(());
    }
}

/// Configures OS-native autostart for CCTV Manager (`--autostart`).
pub fn apply_os_autostart(enabled: bool) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("Không xác định được đường dẫn app: {e}"))?;
    let exe_str = exe.to_string_lossy().to_string();

    #[cfg(target_os = "windows")]
    {
        let mut cmd = Command::new("reg");
        if enabled {
            let val = format!("\"{exe_str}\" --autostart");
            cmd.args([
                "add",
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
                "/v",
                "CCTVManager",
                "/t",
                "REG_SZ",
                "/d",
                &val,
                "/f",
            ]);
        } else {
            cmd.args([
                "delete",
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
                "/v",
                "CCTVManager",
                "/f",
            ]);
        }
        apply_no_window(&mut cmd);
        let _ = cmd.output();
        return Ok(());
    }

    #[cfg(target_os = "macos")]
    {
        if let Ok(home) = std::env::var("HOME") {
            let plist_dir = PathBuf::from(home).join("Library/LaunchAgents");
            let plist_path = plist_dir.join("vn.local.cctv-manager.plist");
            if enabled {
                let _ = std::fs::create_dir_all(&plist_dir);
                let xml = format!(
                    r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>Label</key><string>vn.local.cctv-manager</string>
  <key>ProgramArguments</key><array><string>{exe_str}</string><string>--autostart</string></array>
  <key>RunAtLoad</key><true/>
</dict></plist>"#
                );
                std::fs::write(&plist_path, xml).map_err(|e| e.to_string())?;
            } else if plist_path.exists() {
                let _ = std::fs::remove_file(&plist_path);
            }
        }
        return Ok(());
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Ok(home) = std::env::var("HOME") {
            let auto_dir = PathBuf::from(home).join(".config/autostart");
            let desktop_path = auto_dir.join("cctv-manager.desktop");
            if enabled {
                let _ = std::fs::create_dir_all(&auto_dir);
                let content = format!(
                    "[Desktop Entry]\nType=Application\nName=CCTV Manager\nExec=\"{exe_str}\" --autostart\nX-GNOME-Autostart-enabled=true\n"
                );
                std::fs::write(&desktop_path, content).map_err(|e| e.to_string())?;
            } else if desktop_path.exists() {
                let _ = std::fs::remove_file(&desktop_path);
            }
        }
        Ok(())
    }
}

/// Finds a binary in the system PATH cross-platform (`std::env::split_paths`).
pub fn find_in_path(name: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let c = dir.join(name);
        if c.exists() {
            return Some(c);
        }
    }
    None
}

/// Detects available legacy Internet Explorer (Trident/ActiveX) & Edge IE Mode support on this OS.
pub fn detect_ie_capabilities() -> serde_json::Value {
    #[cfg(target_os = "windows")]
    {
        let ie_x86 = Path::new(r"C:\Program Files (x86)\Internet Explorer\iexplore.exe").exists();
        let ie_x64 = Path::new(r"C:\Program Files\Internet Explorer\iexplore.exe").exists();
        let has_ie = ie_x86 || ie_x64;
        let edge_path = find_msedge_path();
        let has_edge = edge_path.is_some();
        let recommended = if has_ie {
            "ie_com"
        } else if has_edge {
            "edge_ie"
        } else {
            "default"
        };
        serde_json::json!({
            "os": "windows",
            "has_ie": has_ie,
            "has_edge": has_edge,
            "recommended_mode": recommended,
            "note": if has_ie && !has_edge {
                "Windows có sẵn IE 32-bit (ActiveX) — tương thích tốt đầu thu cũ Hikvision/Dahua/KBVision/XMeye."
            } else if has_ie && has_edge {
                "Hỗ trợ cả IE Gốc 32-bit (COM ActiveX) và Microsoft Edge IE Mode."
            } else {
                "Chỉ phát hiện trình duyệt hiện đại — nên dùng thao tác nhanh ISAPI/CGI tích hợp sẵn."
            }
        })
    }
    #[cfg(not(target_os = "windows"))]
    {
        serde_json::json!({
            "os": std::env::consts::OS,
            "has_ie": false,
            "has_edge": false,
            "recommended_mode": "default",
            "note": "ActiveX / Internet Explorer chỉ khả dụng trên Windows. Dùng thao tác nhanh ISAPI/CGI không cần IE."
        })
    }
}

#[cfg(target_os = "windows")]
fn find_msedge_path() -> Option<PathBuf> {
    let candidates = [
        r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
    ];
    for p in candidates {
        let pb = PathBuf::from(p);
        if pb.exists() {
            return Some(pb);
        }
    }
    find_in_path("msedge.exe")
}

/// Opens a legacy NVR/DVR/Camera Web UI using genuine Windows IE (32-bit ActiveX COM) or Edge IE Mode.
pub fn open_url_in_ie_mode(url: &str, mode: &str) -> Result<String, String> {
    let trimmed = url.trim();
    if !(trimmed.starts_with("http://") || trimmed.starts_with("https://")) {
        return Err("URL thiết bị phải bắt đầu bằng http:// hoặc https://".to_string());
    }

    #[cfg(target_os = "windows")]
    {
        let use_edge_first = mode.eq_ignore_ascii_case("edge_ie");

        if use_edge_first {
            if let Some(edge) = find_msedge_path() {
                let mut cmd = Command::new(&edge);
                cmd.args(["--ie-mode-force", trimmed]);
                apply_no_window(&mut cmd);
                cmd.spawn().map_err(|e| format!("Không mở được Edge IE Mode: {e}"))?;
                return Ok(format!(
                    "Đã mở {} bằng Microsoft Edge (IE Mode). Nếu trang chưa tải ActiveX, bật cho phép IE Mode trong Edge Settings.",
                    trimmed
                ));
            }
        }

        // Launch genuine 32-bit Internet Explorer via COM Automation (`InternetExplorer.Application`)
        // Passes URL via environment variable to avoid any shell/script injection and bypasses Win10/11 Edge redirect.
        let ps_script = r#"
$ErrorActionPreference = 'Stop'
$ie = New-Object -ComObject InternetExplorer.Application
$ie.Visible = $true
$ie.Navigate($env:CCTV_TARGET_URL)
"#;
        let mut cmd = Command::new("powershell.exe");
        cmd.args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", ps_script]);
        cmd.env("CCTV_TARGET_URL", trimmed);
        apply_no_window(&mut cmd);
        if let Ok(status) = cmd.status() {
            if status.success() {
                let note = if use_edge_first {
                    "Máy không cài Edge — đã tự động mở bằng Internet Explorer 32-bit (ActiveX)"
                } else {
                    "Đã mở bằng Internet Explorer 32-bit (COM ActiveX — không bị chuyển sang Edge)"
                };
                return Ok(format!("{note}: {trimmed}"));
            }
        }

        // Fallback 1: Direct 32-bit iexplore.exe
        let ie32 = Path::new(r"C:\Program Files (x86)\Internet Explorer\iexplore.exe");
        if ie32.exists() {
            let mut cmd = Command::new(ie32);
            cmd.arg(trimmed);
            cmd.spawn().map_err(|e| format!("Không chạy được iexplore.exe: {e}"))?;
            return Ok(format!("Đã mở bằng Internet Explorer 32-bit: {trimmed}"));
        }

        // Fallback 2: Edge IE Mode
        if let Some(edge) = find_msedge_path() {
            let mut cmd = Command::new(&edge);
            cmd.args(["--ie-mode-force", trimmed]);
            apply_no_window(&mut cmd);
            cmd.spawn().map_err(|e| format!("Không mở được Edge IE Mode: {e}"))?;
            return Ok(format!("Đã mở bằng Microsoft Edge IE Mode: {trimmed}"));
        }

        // Fallback 3: Default browser
        open_url(trimmed)?;
        Ok(format!(
            "Máy không có IE/Edge — đã mở bằng trình duyệt mặc định: {trimmed}"
        ))
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = mode;
        open_url(trimmed)?;
        Ok(format!(
            "IE/ActiveX chỉ có trên Windows — đã mở bằng trình duyệt mặc định: {trimmed}"
        ))
    }
}

/// Opens Windows Internet Options on the Security / ActiveX tab (`inetcpl.cpl,,1`).
pub fn open_ie_security_options() -> Result<String, String> {
    #[cfg(target_os = "windows")]
    {
        let mut cmd = Command::new("rundll32.exe");
        cmd.args(["shell32.dll,Control_RunDLL", "inetcpl.cpl,,1"]);
        apply_no_window(&mut cmd);
        cmd.spawn().map_err(|e| format!("Không mở được Internet Options: {e}"))?;
        return Ok("Đã mở Internet Options -> Security (chọn Trusted Sites -> Custom level để bật ActiveX cho đầu thu cũ).".to_string());
    }
    #[cfg(not(target_os = "windows"))]
    {
        Err("Internet Options (ActiveX) chỉ khả dụng trên Windows.".to_string())
    }
}
