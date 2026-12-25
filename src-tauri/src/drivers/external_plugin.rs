//! Cross-platform Out-of-process External Driver Plugin Loader & Auto-Installer (JSON-RPC 2.0).
//!
//! Supports Windows, Linux, and macOS cleanly:
//! - Manifests can specify `executable_windows`, `executable_linux`, `executable_macos` or generic `executable`.
//! - Clean-room bridge workers (`cctv-driver-worker`) are compiled in-repo with ZERO vendor DLLs,
//!   and auto-installed per OS (locally from `bin/` or automatically downloaded from GitHub Releases by OS/Arch).

use crate::models::{Camera, ExternalDriverInfo, PluginHealthResult, PtzCommand};
use crate::platform;
use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PluginManifest {
    pub id: String,
    pub name: String,
    #[serde(default = "default_ver")]
    pub version: String,
    #[serde(default)]
    pub brands: Vec<String>,
    #[serde(default)]
    pub executable: String,
    #[serde(default)]
    pub executable_windows: Option<String>,
    #[serde(default)]
    pub executable_linux: Option<String>,
    #[serde(default)]
    pub executable_macos: Option<String>,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub license: String,
}

fn default_ver() -> String {
    "1.0.0".to_string()
}

fn resolve_manifest_exe_name(m: &PluginManifest) -> String {
    #[cfg(target_os = "windows")]
    if let Some(ref w) = m.executable_windows {
        if !w.trim().is_empty() {
            return w.clone();
        }
    }
    #[cfg(target_os = "macos")]
    if let Some(ref mac) = m.executable_macos {
        if !mac.trim().is_empty() {
            return mac.clone();
        }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    if let Some(ref lin) = m.executable_linux {
        if !lin.trim().is_empty() {
            return lin.clone();
        }
    }
    platform::bin_name(&m.executable)
}

pub fn ensure_drivers_dir(app_data_dir: &Path) -> PathBuf {
    let dir = app_data_dir.join("drivers");
    let _ = std::fs::create_dir_all(&dir);
    let readme = dir.join("README.txt");
    if !readme.exists() {
        let content = r#"CCTV Manager - Cross-Platform External Driver Plugins (JSON-RPC 2.0)
====================================================================

Supports Windows (.exe), Linux, and macOS sidecar drivers without bundling proprietary vendor DLLs/SOs.
Manifest fields: "executable", "executable_windows", "executable_linux", "executable_macos".
"#;
        let _ = std::fs::write(&readme, content);
    }
    dir
}

pub fn list_external_drivers(app_data_dir: &Path) -> Vec<ExternalDriverInfo> {
    let dir = ensure_drivers_dir(app_data_dir);
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return out;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        if let Ok(text) = std::fs::read_to_string(&path) {
            if let Ok(m) = serde_json::from_str::<PluginManifest>(&text) {
                let exe_name = resolve_manifest_exe_name(&m);
                let exe_path = if Path::new(&exe_name).is_absolute() {
                    PathBuf::from(&exe_name)
                } else {
                    dir.join(&exe_name)
                };
                out.push(ExternalDriverInfo {
                    id: m.id,
                    name: m.name,
                    version: m.version,
                    brands: m.brands,
                    executable: exe_path.to_string_lossy().to_string(),
                    ready: exe_path.exists(),
                    description: m.description,
                    license: m.license,
                    manifest_path: path.to_string_lossy().to_string(),
                });
            }
        }
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out
}

pub fn import_driver_manifest(app_data_dir: &Path, json_content: &str) -> Result<String, String> {
    let m: PluginManifest =
        serde_json::from_str(json_content).map_err(|e| format!("Manifest JSON không hợp lệ: {e}"))?;
    let safe_id: String = m
        .id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    if safe_id.is_empty() {
        return Err("Plugin ID không hợp lệ".to_string());
    }
    let dir = ensure_drivers_dir(app_data_dir);
    let path = dir.join(format!("{safe_id}.json"));
    std::fs::write(&path, serde_json::to_string_pretty(&m).unwrap_or_default())
        .map_err(|e| e.to_string())?;
    Ok(format!("Đã nhập manifest plugin '{}'", m.name))
}

/// Locates the clean built-in `cctv-driver-worker` binary for the current OS (alongside exe or in `bin/`).
fn find_local_worker_template(app_data_dir: &Path) -> Option<PathBuf> {
    let worker_name = platform::bin_name("cctv-driver-worker");
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for c in [
                dir.join(&worker_name),
                dir.join("bin").join(&worker_name),
                dir.join("resources").join(&worker_name),
            ] {
                if c.exists() {
                    return Some(c);
                }
            }
        }
    }
    let app_bin = app_data_dir.join("bin").join(&worker_name);
    if app_bin.exists() {
        return Some(app_bin);
    }
    // Reuse any already-installed sibling worker inside drivers/
    let drv_dir = app_data_dir.join("drivers");
    for fallback in [
        "dahua-sdk-worker",
        "hik-sdk-worker",
        "p2p-bridge",
        "tapo-driver",
    ] {
        let p = drv_dir.join(platform::bin_name(fallback));
        if p.exists() {
            return Some(p);
        }
    }
    None
}

/// One-click OS-aware installer for the 4 clean protocol bridge plugins.
/// Uses the local matching-OS `cctv-driver-worker` if present, or downloads it from `download_url` by OS/Arch.
pub async fn install_builtin_driver_plugin(
    app_data_dir: &Path,
    plugin_id: &str,
    download_base_url: Option<&str>,
) -> Result<String, String> {
    let (name, brands, stem, desc, license) = match plugin_id {
        "tapo-klap" => (
            "TP-Link Tapo KLAP (Community Driver)",
            vec!["Tapo".to_string(), "TP-Link".to_string()],
            "tapo-driver",
            "Cầu nối JSON-RPC 2.0 đa nền tảng cho camera TP-Link Tapo.",
            "GPL-3.0-or-later (Clean Bridge)",
        ),
        "hikvision-sdk-bridge" => (
            "Hikvision HCNetSDK Bridge (P2P / Native)",
            vec!["Hikvision".to_string(), "HiLook".to_string()],
            "hik-sdk-worker",
            "Cầu nối JSON-RPC 2.0 đa nền tảng (tự nhận HCNetSDK.dll / libhcnetsdk.so nếu người dùng đặt vào sdk/).",
            "GPL-3.0-or-later (Clean Bridge · Không kèm DLL hãng)",
        ),
        "dahua-sdk-bridge" => (
            "Dahua / IMOU / KBVision NetSDK Bridge",
            vec!["Dahua".to_string(), "IMOU".to_string(), "KBVision".to_string()],
            "dahua-sdk-worker",
            "Cầu nối JSON-RPC 2.0 đa nền tảng (tự nhận dhnetsdk.dll / libdhnetsdk.so nếu người dùng đặt vào sdk/).",
            "GPL-3.0-or-later (Clean Bridge · Không kèm DLL hãng)",
        ),
        "danale-ezviz-p2p-bridge" => (
            "Danale / Zesic / EZVIZ P2P Sidecar Bridge",
            vec!["Danale".to_string(), "Zesic".to_string(), "EZVIZ".to_string()],
            "p2p-bridge",
            "Cầu nối JSON-RPC 2.0 đa nền tảng cho hệ Danale / Zesic / EZVIZ.",
            "GPL-3.0-or-later (Clean Bridge)",
        ),
        _ => return Err(format!("Không nhận diện được mã plugin '{plugin_id}'")),
    };

    let dir = ensure_drivers_dir(app_data_dir);
    let target_exe_name = platform::bin_name(stem);
    let target_exe_path = dir.join(&target_exe_name);

    // 1. Copy local matching-OS worker if bundled/available on machine
    let mut source_note = "bản dựng cục bộ theo hệ điều hành";
    if let Some(local_worker) = find_local_worker_template(app_data_dir) {
        if local_worker != target_exe_path {
            std::fs::copy(&local_worker, &target_exe_path)
                .map_err(|e| format!("Không thể chép tệp cầu nối {target_exe_name}: {e}"))?;
        }
        platform::ensure_executable(&target_exe_path);
    } else if let Some(base_url) = download_base_url.filter(|s| !s.trim().is_empty()) {
        // 2. Otherwise auto-download matching OS/Arch worker from configured GitHub Releases URL
        let tag = platform::os_arch_tag();
        let ext = if cfg!(target_os = "windows") { ".exe" } else { "" };
        let url = format!(
            "{}/cctv-driver-worker-{tag}{ext}",
            base_url.trim_end_matches('/')
        );
        let client = reqwest::Client::builder()
            .user_agent("CCTV-Manager/2.0")
            .timeout(std::time::Duration::from_secs(60))
            .build()
            .map_err(|e| e.to_string())?;
        let resp = client
            .get(&url)
            .send()
            .await
            .map_err(|e| format!("Lỗi tải cầu nối {tag}: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("Không tải được bản cầu nối {tag} (HTTP {})", resp.status().as_u16()));
        }
        let bytes = resp.bytes().await.map_err(|e| e.to_string())?;
        std::fs::write(&target_exe_path, &bytes).map_err(|e| e.to_string())?;
        platform::ensure_executable(&target_exe_path);
        source_note = "tải tự động theo OS từ GitHub Releases";
    } else {
        source_note = "chỉ tạo manifest (chưa có cctv-driver-worker cục bộ)";
    }

    // 3. Write cross-platform manifest supporting Windows, Linux & macOS
    let manifest = PluginManifest {
        id: plugin_id.to_string(),
        name: name.to_string(),
        version: "1.0.0".to_string(),
        brands,
        executable: format!("{stem}.exe"),
        executable_windows: Some(format!("{stem}.exe")),
        executable_linux: Some(stem.to_string()),
        executable_macos: Some(stem.to_string()),
        args: vec!["--stdio".to_string()],
        description: desc.to_string(),
        license: license.to_string(),
    };
    let manifest_path = dir.join(format!("{plugin_id}.json"));
    std::fs::write(
        &manifest_path,
        serde_json::to_string_pretty(&manifest).unwrap_or_default(),
    )
    .map_err(|e| e.to_string())?;

    Ok(format!(
        "Đã cài đặt '{name}' cho {} ({source_note})",
        platform::os_arch_tag()
    ))
}

pub fn delete_external_driver(app_data_dir: &Path, id: &str) -> Result<String, String> {
    let dir = ensure_drivers_dir(app_data_dir);
    let drivers = list_external_drivers(app_data_dir);
    if let Some(d) = drivers.into_iter().find(|x| x.id == id) {
        let mp = PathBuf::from(&d.manifest_path);
        if mp.exists() {
            let _ = std::fs::remove_file(&mp);
        }
        let exe = PathBuf::from(&d.executable);
        if exe.starts_with(&dir) && exe.exists() {
            let _ = std::fs::remove_file(&exe);
        }
        return Ok(format!("Đã gỡ bỏ plugin '{}'", d.name));
    }
    Err(format!("Không tìm thấy plugin '{id}'"))
}

pub fn find_plugin_for_camera(app_data_dir: &Path, cam: &Camera) -> Option<ExternalDriverInfo> {
    let drivers = list_external_drivers(app_data_dir);
    if let Some(id) = cam.control_protocol.strip_prefix("plugin:") {
        return drivers.into_iter().find(|d| d.id == id && d.ready);
    }
    let brand_l = cam.brand.to_lowercase();
    drivers.into_iter().find(|d| {
        d.ready
            && d.brands
                .iter()
                .any(|b| brand_l.contains(&b.to_lowercase()) || b.to_lowercase().contains(&brand_l))
    })
}

fn call_plugin_rpc(
    driver: &ExternalDriverInfo,
    method: &str,
    params: serde_json::Value,
) -> Result<serde_json::Value, String> {
    if !driver.ready {
        return Err(format!("External plugin '{}' không tìm thấy file chạy", driver.id));
    }
    let manifest_text = std::fs::read_to_string(&driver.manifest_path).unwrap_or_default();
    let args: Vec<String> = serde_json::from_str::<PluginManifest>(&manifest_text)
        .map(|m| m.args)
        .unwrap_or_default();

    let mut cmd = Command::new(&driver.executable);
    cmd.args(&args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    platform::apply_no_window(&mut cmd);

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Không khởi chạy được plugin '{}': {e}", driver.id))?;

    let req = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": method,
        "params": params
    });

    if let Some(mut stdin) = child.stdin.take() {
        let line = format!("{}\n", req);
        stdin.write_all(line.as_bytes()).map_err(|e| e.to_string())?;
        let _ = stdin.flush();
    }

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "Plugin không mở stdout".to_string())?;
    let mut reader = BufReader::new(stdout);
    let mut response_line = String::new();
    reader
        .read_line(&mut response_line)
        .map_err(|e| format!("Lỗi đọc phản hồi plugin: {e}"))?;
    let _ = child.kill();
    let _ = child.wait();

    let val: serde_json::Value = serde_json::from_str(response_line.trim())
        .map_err(|e| format!("Phản hồi JSON-RPC từ plugin không hợp lệ: {e}"))?;
    if let Some(err) = val.get("error") {
        return Err(format!("Plugin '{}' báo lỗi: {}", driver.id, err));
    }
    Ok(val["result"].clone())
}

pub fn invoke_plugin_ptz(
    driver: &ExternalDriverInfo,
    cam: &Camera,
    cmd: &PtzCommand,
) -> Result<String, String> {
    let res = call_plugin_rpc(
        driver,
        "ptz_control",
        serde_json::json!({
            "camera": cam,
            "command": cmd,
        }),
    )?;
    Ok(res["message"]
        .as_str()
        .map(|s| format!("Plugin {}: {s}", driver.id))
        .unwrap_or_else(|| format!("Plugin {}: Đã gửi lệnh {}", driver.id, cmd.action)))
}

/// Live JSON-RPC 2.0 health check (`ping`) against an installed external driver worker.
pub fn ping_external_driver(app_data_dir: &Path, id: &str) -> PluginHealthResult {
    let drivers = list_external_drivers(app_data_dir);
    let Some(driver) = drivers.into_iter().find(|d| d.id == id) else {
        return PluginHealthResult {
            id: id.to_string(),
            ok: false,
            sdk_ready: false,
            message: "Plugin chưa được cài đặt".to_string(),
        };
    };
    if !driver.ready {
        return PluginHealthResult {
            id: id.to_string(),
            ok: false,
            sdk_ready: false,
            message: format!("Thiếu tệp chạy: {}", driver.executable),
        };
    }
    match call_plugin_rpc(&driver, "ping", serde_json::json!({})) {
        Ok(res) => {
            let ok = res["ok"].as_bool().unwrap_or(true);
            let sdk_ready = res["sdk_ready"].as_bool().unwrap_or(false);
            let message = res["message"]
                .as_str()
                .map(|s| s.to_string())
                .unwrap_or_else(|| "Cầu nối phản hồi JSON-RPC 2.0 OK".to_string());
            PluginHealthResult {
                id: id.to_string(),
                ok,
                sdk_ready,
                message,
            }
        }
        Err(e) => PluginHealthResult {
            id: id.to_string(),
            ok: false,
            sdk_ready: false,
            message: e,
        },
    }
}
