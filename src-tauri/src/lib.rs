mod cloud_quota;
mod db;
mod drivers;
mod field_tools;
mod integrations;
mod mcp_server;
mod media;
mod models;
mod onvif;
mod platform;
mod sadp;
mod web_server;

use chrono::{Datelike, Local, Timelike};
use db::Database;
use mcp_server::{start_mcp_http_server, McpServerHandle};
use media::MediaEngine;
use models::*;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use sysinfo::{Disks, System};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder};
use web_server::{detect_lan_urls, start_webapp_server, WebAppHandle};

pub struct AppState {
    pub db: Arc<Database>,
    pub media: Arc<MediaEngine>,
    pub sys: Mutex<System>,
    pub mcp: tokio::sync::Mutex<Option<McpServerHandle>>,
    pub webapp: Arc<tokio::sync::Mutex<Option<WebAppHandle>>>,
    pub sd_stream: drivers::sd_playback::SdStreamServer,
    pub quota: Arc<cloud_quota::CloudQuotaEngine>,
    pub edition: EditionProfile,
    pub app_data_dir: PathBuf,
}

#[tauri::command]
async fn get_system_stats(state: State<'_, AppState>) -> Result<SystemStats, String> {
    let (cpu, ram_used, ram_total, disk_free, drives) = {
        let mut sys = state.sys.lock().unwrap();
        sys.refresh_cpu_usage();
        sys.refresh_memory();
        let cpu = sys.global_cpu_usage();
        let ram_total = (sys.total_memory() as f64) / 1024.0 / 1024.0 / 1024.0;
        let ram_used = (sys.used_memory() as f64) / 1024.0 / 1024.0 / 1024.0;

        let disks = Disks::new_with_refreshed_list();
        let mut drives = Vec::new();
        let mut max_free = 0.0_f64;
        for d in disks.list() {
            let mount = d.mount_point().to_string_lossy().to_string();
            let total_gb = (d.total_space() as f64) / 1024.0 / 1024.0 / 1024.0;
            let free_gb = (d.available_space() as f64) / 1024.0 / 1024.0 / 1024.0;
            if free_gb > max_free {
                max_free = free_gb;
            }
            drives.push(DriveInfo {
                mount,
                total_gb,
                free_gb,
                used_gb: (total_gb - free_gb).max(0.0),
            });
        }
        (cpu, ram_used, ram_total, max_free, drives)
    };

    let cams = state.db.list_cameras().unwrap_or_default();
    let online_count = cams.iter().filter(|c| c.status == "online").count();
    let active_recordings = state.media.active_recording_count();
    let go2rtc_running = state.media.is_go2rtc_running();
    let mcp_guard = state.mcp.try_lock();
    let (mcp_running, mcp_port) = match mcp_guard {
        Ok(ref g) => match g.as_ref() {
            Some(h) => (true, h.running_port),
            None => (false, 3840),
        },
        Err(_) => (false, 3840),
    };

    Ok(SystemStats {
        cpu_percent: cpu,
        ram_used_gb: ram_used,
        ram_total_gb: ram_total,
        disk_free_gb: disk_free,
        drives,
        go2rtc_running,
        go2rtc_port: state.media.go2rtc_port,
        active_streams: online_count,
        active_recordings,
        camera_count: cams.len(),
        online_count,
        mcp_running,
        mcp_port,
    })
}

#[tauri::command]
fn get_binary_status(state: State<'_, AppState>) -> BinaryStatus {
    state.media.binary_status()
}

#[tauri::command]
async fn ensure_go2rtc(state: State<'_, AppState>) -> Result<u16, String> {
    let port = state.media.start_go2rtc()?;
    let cams = state.db.list_cameras().unwrap_or_default();
    for cam in cams {
        let _ = state.media.sync_camera_to_go2rtc(&cam).await;
    }
    Ok(port)
}

#[tauri::command]
fn list_cameras(state: State<'_, AppState>) -> Result<Vec<Camera>, String> {
    state.db.list_cameras()
}

#[tauri::command]
async fn save_camera(state: State<'_, AppState>, mut camera: Camera) -> Result<Camera, String> {
    if camera.id.trim().is_empty() {
        camera.id = format!("cam_{}", &uuid::Uuid::new_v4().to_string()[..8]);
    }
    if camera.created_at.trim().is_empty() {
        camera.created_at = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    }
    if camera.main_rtsp.trim().is_empty() && !camera.ip.trim().is_empty() {
        let (main, sub) = build_brand_rtsp(
            &camera.brand,
            &camera.ip,
            camera.port,
            &camera.username,
            &camera.password,
            camera.channel.max(1),
        );
        camera.main_rtsp = main;
        if camera.sub_rtsp.trim().is_empty() {
            camera.sub_rtsp = sub;
        }
    }
    // Quick TCP health check
    let ip_c = camera.ip.clone();
    let port_c = camera.port;
    let reachable = tokio::task::spawn_blocking(move || onvif::check_tcp_port(&ip_c, port_c, 700))
        .await
        .unwrap_or(false);
    camera.status = if reachable {
        "online".to_string()
    } else {
        "offline".to_string()
    };

    state.db.upsert_camera(&camera)?;
    let _ = state.media.sync_camera_to_go2rtc(&camera).await;
    Ok(camera)
}

#[tauri::command]
fn delete_camera(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.media.stop_recording(&id);
    state.db.delete_camera(&id)
}

#[tauri::command]
async fn check_cameras_health(state: State<'_, AppState>) -> Result<Vec<Camera>, String> {
    let mut cams = state.db.list_cameras()?;
    for cam in &mut cams {
        let ip = cam.ip.clone();
        let port = cam.port;
        let ok = tokio::task::spawn_blocking(move || onvif::check_tcp_port(&ip, port, 600))
            .await
            .unwrap_or(false);
        cam.status = if ok { "online" } else { "offline" }.to_string();
        let _ = state.db.update_camera_status(&cam.id, &cam.status);
        if ok {
            let _ = state.media.sync_camera_to_go2rtc(cam).await;
        }
    }
    Ok(cams)
}

#[tauri::command]
async fn scan_lan_onvif(
    state: State<'_, AppState>,
    bind_ip: Option<String>,
) -> Result<Vec<DiscoveredDevice>, String> {
    let existing: Vec<String> = state
        .db
        .list_cameras()
        .unwrap_or_default()
        .into_iter()
        .map(|c| c.ip)
        .collect();
    tokio::task::spawn_blocking(move || onvif::discover_onvif_devices(&existing, bind_ip.as_deref()))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn list_network_interfaces() -> Result<Vec<NetworkInterfaceInfo>, String> {
    tokio::task::spawn_blocking(integrations::list_windows_nics)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn diagnose_hardware() -> Result<HardwareDiagnostics, String> {
    tokio::task::spawn_blocking(integrations::diagnose_hardware_windows)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn probe_rtsp_stream(
    state: State<'_, AppState>,
    rtsp_url: String,
    use_tcp: bool,
) -> Result<ProbeResult, String> {
    let media = state.media.clone();
    tokio::task::spawn_blocking(move || media.probe_rtsp(&rtsp_url, use_tcp))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn test_tcp_route(host: String, port: u16) -> Result<bool, String> {
    tokio::task::spawn_blocking(move || onvif::check_tcp_port(&host, port, 1500))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn capture_camera_snapshot(
    state: State<'_, AppState>,
    camera_id: String,
    use_sub: bool,
) -> Result<String, String> {
    let cams = state.db.list_cameras()?;
    let cam = cams
        .into_iter()
        .find(|c| c.id == camera_id)
        .ok_or_else(|| "Không tìm thấy camera".to_string())?;

    // Fast path: native HTTP snapshot (Hikvision ISAPI / Dahua CGI / Hi3510 CGI) without ONVIF or FFmpeg
    if let Some(bytes) = drivers::try_native_snapshot(&cam).await {
        use base64::Engine;
        return Ok(format!(
            "data:image/jpeg;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(bytes)
        ));
    }

    let rtsp = if use_sub && !cam.sub_rtsp.is_empty() {
        cam.sub_rtsp.clone()
    } else {
        cam.main_rtsp.clone()
    };

    // For DVRIP or go2rtc-managed streams, fetch frame directly from go2rtc if running
    if rtsp.starts_with("dvrip://") || state.media.is_go2rtc_running() {
        let stream_name = if use_sub {
            format!("{}_sub", cam.id)
        } else {
            format!("{}_main", cam.id)
        };
        let url = format!(
            "http://127.0.0.1:{}/api/frame.jpeg?src={}",
            state.media.go2rtc_port, stream_name
        );
        if let Ok(client) = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(3))
            .build()
        {
            if let Ok(resp) = client.get(&url).send().await {
                if resp.status().is_success() {
                    if let Ok(bytes) = resp.bytes().await {
                        if bytes.len() >= 128 {
                            use base64::Engine;
                            return Ok(format!(
                                "data:image/jpeg;base64,{}",
                                base64::engine::general_purpose::STANDARD.encode(bytes)
                            ));
                        }
                    }
                }
            }
        }
    }

    let use_tcp = cam.use_tcp;
    let media = state.media.clone();
    tokio::task::spawn_blocking(move || media.capture_snapshot_base64(&rtsp, use_tcp, None))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn control_ptz(state: State<'_, AppState>, cmd: PtzCommand) -> Result<String, String> {
    let cams = state.db.list_cameras()?;
    let cam = cams
        .into_iter()
        .find(|c| c.id == cmd.camera_id)
        .ok_or_else(|| "Chưa chọn camera".to_string())?;
    drivers::dispatch_ptz(&cam, &cmd, &state.app_data_dir).await
}

#[tauri::command]
async fn auto_probe_camera_protocol(
    ip: String,
    rtsp_port: u16,
    http_port: u16,
    username: String,
    password: String,
    brand_hint: String,
) -> Result<AutoProbeResult, String> {
    Ok(drivers::auto_probe_camera(
        &ip,
        rtsp_port,
        http_port,
        &username,
        &password,
        &brand_hint,
    )
    .await)
}

#[tauri::command]
fn get_os_arch_tag() -> String {
    platform::os_arch_tag()
}

#[tauri::command]
fn list_external_drivers(state: State<'_, AppState>) -> Vec<ExternalDriverInfo> {
    drivers::external_plugin::list_external_drivers(&state.app_data_dir)
}

#[tauri::command]
async fn install_driver_plugin(
    state: State<'_, AppState>,
    plugin_id: String,
    download_base_url: Option<String>,
) -> Result<String, String> {
    drivers::external_plugin::install_builtin_driver_plugin(
        &state.app_data_dir,
        &plugin_id,
        download_base_url.as_deref(),
    )
    .await
}

#[tauri::command]
fn open_drivers_folder(state: State<'_, AppState>) -> Result<String, String> {
    let dir = drivers::external_plugin::ensure_drivers_dir(&state.app_data_dir);
    platform::open_folder(&dir);
    Ok(dir.to_string_lossy().to_string())
}

#[tauri::command]
fn import_external_driver_manifest(
    state: State<'_, AppState>,
    json_content: String,
) -> Result<String, String> {
    drivers::external_plugin::import_driver_manifest(&state.app_data_dir, &json_content)
}

#[tauri::command]
fn delete_external_driver(state: State<'_, AppState>, id: String) -> Result<String, String> {
    drivers::external_plugin::delete_external_driver(&state.app_data_dir, &id)
}

#[tauri::command]
async fn test_external_driver(
    state: State<'_, AppState>,
    id: String,
) -> Result<PluginHealthResult, String> {
    let dir = state.app_data_dir.clone();
    tokio::task::spawn_blocking(move || drivers::external_plugin::ping_external_driver(&dir, &id))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn test_media_tool(
    state: State<'_, AppState>,
    tool: String,
) -> Result<PluginHealthResult, String> {
    match tool.as_str() {
        "go2rtc" => {
            let port = state.media.go2rtc_port;
            let client = reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(2))
                .build()
                .map_err(|e| e.to_string())?;
            if let Ok(r) = client.get(format!("http://127.0.0.1:{port}/api")).send().await {
                if r.status().is_success() {
                    let ver = r
                        .json::<serde_json::Value>()
                        .await
                        .ok()
                        .and_then(|v| v["version"].as_str().map(|s| s.to_string()))
                        .unwrap_or_default();
                    let label = if ver.is_empty() {
                        format!("go2rtc đang hoạt động ổn định trên cổng :{port}")
                    } else {
                        format!("go2rtc v{} đang hoạt động ổn định trên cổng :{port}", ver.trim_start_matches('v'))
                    };
                    return Ok(PluginHealthResult {
                        id: "go2rtc".to_string(),
                        ok: true,
                        sdk_ready: true,
                        message: label,
                    });
                }
            }
            // Try starting go2rtc if binary exists
            if state.media.resolve_binary("go2rtc.exe").is_some() {
                if state.media.start_go2rtc().is_ok() {
                    tokio::time::sleep(std::time::Duration::from_millis(600)).await;
                    if let Ok(r) = client.get(format!("http://127.0.0.1:{port}/api")).send().await {
                        if r.status().is_success() {
                            return Ok(PluginHealthResult {
                                id: "go2rtc".to_string(),
                                ok: true,
                                sdk_ready: true,
                                message: format!("Đã khởi chạy lại go2rtc, đang hoạt động trên cổng :{port}"),
                            });
                        }
                    }
                }
                return Ok(PluginHealthResult {
                    id: "go2rtc".to_string(),
                    ok: false,
                    sdk_ready: false,
                    message: "Đã tìm thấy go2rtc nhưng API chưa phản hồi".to_string(),
                });
            }
            Ok(PluginHealthResult {
                id: "go2rtc".to_string(),
                ok: false,
                sdk_ready: false,
                message: "Chưa cài đặt go2rtc".to_string(),
            })
        }
        "ffmpeg" => {
            let Some(ff) = state.media.resolve_binary("ffmpeg.exe") else {
                return Ok(PluginHealthResult {
                    id: "ffmpeg".to_string(),
                    ok: false,
                    sdk_ready: false,
                    message: "Chưa tìm thấy FFmpeg trong bin/ hoặc PATH".to_string(),
                });
            };
            let res = tokio::task::spawn_blocking(move || {
                let mut cmd = std::process::Command::new(&ff);
                cmd.arg("-version");
                platform::apply_no_window(&mut cmd);
                cmd.output()
            })
            .await
            .map_err(|e| e.to_string())?;
            match res {
                Ok(out) if out.status.success() => {
                    let first = String::from_utf8_lossy(&out.stdout)
                        .lines()
                        .next()
                        .unwrap_or("FFmpeg OK")
                        .trim()
                        .to_string();
                    state.media.invalidate_gpu_cache();
                    let gpus = state.media.detect_gpu_encoders();
                    let gpu_note = if gpus.is_empty() {
                        "CPU libx264".to_string()
                    } else {
                        gpus.join(", ")
                    };
                    Ok(PluginHealthResult {
                        id: "ffmpeg".to_string(),
                        ok: true,
                        sdk_ready: true,
                        message: format!("Đang hoạt động · GPU: {gpu_note} · {first}"),
                    })
                }
                _ => Ok(PluginHealthResult {
                    id: "ffmpeg".to_string(),
                    ok: false,
                    sdk_ready: false,
                    message: "FFmpeg không phản hồi lệnh -version".to_string(),
                }),
            }
        }
        "mpv" => {
            let Some(mpv) = state.media.resolve_binary("mpv.exe") else {
                return Ok(PluginHealthResult {
                    id: "mpv".to_string(),
                    ok: false,
                    sdk_ready: false,
                    message: "Chưa cài đặt Native GPU Player (mpv) trong bin/mpv/ hoặc PATH"
                        .to_string(),
                });
            };
            let res = tokio::task::spawn_blocking(move || {
                let mut cmd = std::process::Command::new(&mpv);
                cmd.arg("--version");
                platform::apply_no_window(&mut cmd);
                cmd.output()
            })
            .await
            .map_err(|e| e.to_string())?;
            match res {
                Ok(out) if out.status.success() => {
                    let first = String::from_utf8_lossy(&out.stdout)
                        .lines()
                        .next()
                        .unwrap_or("mpv OK")
                        .trim()
                        .to_string();
                    Ok(PluginHealthResult {
                        id: "mpv".to_string(),
                        ok: true,
                        sdk_ready: true,
                        message: format!(
                            "Đang hoạt động · Giải mã cứng H.265/4K 0% chuyển mã · {first}"
                        ),
                    })
                }
                _ => Ok(PluginHealthResult {
                    id: "mpv".to_string(),
                    ok: false,
                    sdk_ready: false,
                    message: "mpv không phản hồi lệnh --version".to_string(),
                }),
            }
        }
        "local_ai" => {
            let st = drivers::ai_plugin::get_status(&state.app_data_dir);
            if st.installed && st.yolox_ready && st.pose_ready {
                Ok(PluginHealthResult {
                    id: "local_ai".to_string(),
                    ok: true,
                    sdk_ready: true,
                    message: format!(
                        "AI Cục bộ đang hoạt động (YOLOX {:.1} MB + Pose {:.1} MB · {})",
                        st.yolox_size_mb, st.pose_size_mb, st.provider
                    ),
                })
            } else {
                Ok(PluginHealthResult {
                    id: "local_ai".to_string(),
                    ok: false,
                    sdk_ready: false,
                    message: "Plugin AI Cục bộ chưa được cài đặt đầy đủ".to_string(),
                })
            }
        }
        _ => Err("Công cụ không hợp lệ".to_string()),
    }
}

#[tauri::command]
fn open_media_bin_folder(state: State<'_, AppState>) -> Result<String, String> {
    let dir = state.app_data_dir.join("bin");
    let _ = std::fs::create_dir_all(&dir);
    platform::open_folder(&dir);
    Ok(dir.to_string_lossy().to_string())
}

#[tauri::command]
async fn install_go2rtc_plugin(state: State<'_, AppState>) -> Result<String, String> {
    let bin_dir = state.app_data_dir.join("bin");
    std::fs::create_dir_all(&bin_dir).map_err(|e| e.to_string())?;
    let tmp_dir = state.app_data_dir.join("tmp_go2rtc_update");
    let _ = std::fs::remove_dir_all(&tmp_dir);
    std::fs::create_dir_all(&tmp_dir).map_err(|e| e.to_string())?;

    let (asset_name, archive_kind) = platform::go2rtc_release_asset();
    let download_url = format!(
        "https://github.com/AlexxIT/go2rtc/releases/latest/download/{asset_name}"
    );
    let go2rtc_bin_name = platform::bin_name("go2rtc");

    let client = reqwest::Client::builder()
        .user_agent("CCTV-Manager/2.0")
        .timeout(std::time::Duration::from_secs(90))
        .build()
        .map_err(|e| e.to_string())?;

    // Skip download when the installed version already equals the latest GitHub release
    let current_ver = state.media.binary_status().go2rtc_version;
    if !current_ver.is_empty() {
        if let Ok(r) = client
            .get("https://api.github.com/repos/AlexxIT/go2rtc/releases/latest")
            .timeout(std::time::Duration::from_secs(10))
            .send()
            .await
        {
            if let Ok(v) = r.json::<serde_json::Value>().await {
                if let Some(tag) = v["tag_name"].as_str() {
                    let norm = |s: &str| s.trim().trim_start_matches('v').to_string();
                    if norm(tag) == norm(&current_ver) {
                        let _ = std::fs::remove_dir_all(&tmp_dir);
                        return Ok(format!(
                            "go2rtc đang ở bản mới nhất {current_ver} — không cần cập nhật thêm."
                        ));
                    }
                }
            }
        }
    }

    let resp = client
        .get(&download_url)
        .send()
        .await
        .map_err(|e| format!("Lỗi tải go2rtc ({asset_name}) từ GitHub: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("GitHub trả về HTTP {} cho {asset_name}", resp.status().as_u16()));
    }
    let bytes = resp.bytes().await.map_err(|e| e.to_string())?;

    let extracted_bin = if archive_kind == "zip" || archive_kind == "tar.gz" {
        let arc_path = tmp_dir.join(asset_name);
        std::fs::write(&arc_path, &bytes).map_err(|e| e.to_string())?;

        let ap = arc_path.to_string_lossy().to_string();
        let td = tmp_dir.to_string_lossy().to_string();
        let kind = archive_kind.to_string();
        let status = tokio::task::spawn_blocking(move || {
            if kind == "tar.gz" {
                let mut cmd = std::process::Command::new("tar");
                cmd.args(["-xzf", &ap, "-C", &td]);
                platform::apply_no_window(&mut cmd);
                cmd.status()
            } else {
                #[cfg(target_os = "windows")]
                {
                    let mut cmd = std::process::Command::new("powershell");
                    cmd.args([
                        "-NoProfile",
                        "-Command",
                        &format!("Expand-Archive -Path '{ap}' -DestinationPath '{td}' -Force"),
                    ]);
                    platform::apply_no_window(&mut cmd);
                    cmd.status()
                }
                #[cfg(not(target_os = "windows"))]
                {
                    std::process::Command::new("unzip")
                        .args(["-o", &ap, "-d", &td])
                        .status()
                }
            }
        })
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;

        if !status.success() {
            let _ = std::fs::remove_dir_all(&tmp_dir);
            return Err(format!("Giải nén {asset_name} thất bại"));
        }

        let found = std::fs::read_dir(&tmp_dir).ok().and_then(|rd| {
            rd.flatten().map(|e| e.path()).find(|p| {
                if !p.is_file() {
                    return false;
                }
                let fname = p
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or_default()
                    .to_lowercase();
                if fname.ends_with(".zip") || fname.ends_with(".tar.gz") {
                    return false;
                }
                #[cfg(target_os = "windows")]
                {
                    fname.ends_with(".exe")
                }
                #[cfg(not(target_os = "windows"))]
                {
                    fname.contains("go2rtc")
                }
            })
        });
        let Some(p) = found else {
            let _ = std::fs::remove_dir_all(&tmp_dir);
            return Err(format!("Không thấy tệp thực thi go2rtc trong {asset_name}"));
        };
        p
    } else {
        let raw_bin = tmp_dir.join(&go2rtc_bin_name);
        std::fs::write(&raw_bin, &bytes).map_err(|e| e.to_string())?;
        raw_bin
    };

    // Stop running go2rtc cleanly so the binary file lock is completely released
    state.media.shutdown();
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;

    // Build target paths (prioritize exe_dir/bin if present, plus app_data/bin)
    let mut targets = vec![bin_dir.join(&go2rtc_bin_name)];
    if let Ok(cur_exe) = std::env::current_exe() {
        if let Some(dir) = cur_exe.parent() {
            let exe_bin = dir.join("bin");
            if exe_bin.exists() {
                targets.push(exe_bin.join(&go2rtc_bin_name));
            }
        }
    }

    let mut copied_any = false;
    let mut last_err = String::new();
    for dst in &targets {
        let mut ok = false;
        for attempt in 0..5 {
            match std::fs::copy(&extracted_bin, dst) {
                Ok(_) => {
                    platform::ensure_executable(dst);
                    ok = true;
                    break;
                }
                Err(e) => {
                    last_err = format!("{} ({e})", dst.display());
                    #[cfg(target_os = "windows")]
                    if attempt == 1 {
                        // Release any stale orphan go2rtc.exe holding a file lock on Windows
                        let mut tk = std::process::Command::new("taskkill");
                        tk.args(["/F", "/IM", "go2rtc.exe"]);
                        platform::apply_no_window(&mut tk);
                        let _ = tk.output();
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(350)).await;
                }
            }
        }
        if ok {
            copied_any = true;
        }
    }
    let _ = std::fs::remove_dir_all(&tmp_dir);

    if !copied_any {
        let _ = state.media.start_go2rtc();
        return Err(format!("Không thể ghi đè tệp go2rtc (file đang bị khóa): {last_err}"));
    }

    state.media.start_go2rtc()?;
    // Wait up to 4 seconds for go2rtc HTTP API to come online and read live version
    let mut live_ver = String::new();
    for _ in 0..10 {
        tokio::time::sleep(std::time::Duration::from_millis(400)).await;
        if let Ok(r) = client
            .get(format!("http://127.0.0.1:{}/api", state.media.go2rtc_port))
            .timeout(std::time::Duration::from_secs(2))
            .send()
            .await
        {
            if let Ok(v) = r.json::<serde_json::Value>().await {
                if let Some(ver) = v["version"].as_str() {
                    live_ver = format!(" v{}", ver.trim_start_matches('v'));
                    break;
                }
            }
        }
    }

    if let Ok(cams) = state.db.list_cameras() {
        for cam in cams {
            let _ = state.media.sync_camera_to_go2rtc(&cam).await;
        }
    }
    Ok(format!(
        "Đã cập nhật go2rtc{live_ver} ({asset_name}) cho {} và khởi động lại thành công!",
        platform::os_arch_tag()
    ))
}

#[tauri::command]
async fn install_mpv_plugin(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let emit_prog = |pct: u32, msg: &str| {
        let _ = app.emit(
            "mpv-plugin-progress",
            serde_json::json!({ "percent": pct, "message": msg }),
        );
    };

    #[cfg(not(target_os = "windows"))]
    {
        let _ = emit_prog;
        if let Some(p) = state.media.resolve_binary("mpv") {
            return Ok(format!(
                "Đã tìm thấy mpv trên hệ thống tại {} (sẵn sàng phát H.265/4K 0% chuyển mã).",
                p.display()
            ));
        }
        return Err(
            "Trên Linux/macOS, vui lòng cài mpv qua trình quản lý gói: 'sudo apt install mpv' (Linux) hoặc 'brew install mpv' (macOS)."
                .to_string(),
        );
    }

    #[cfg(target_os = "windows")]
    {
        emit_prog(8, "Đang tìm bản phát hành mpv mới nhất trên GitHub (GPLv2+/LGPL)...");
        let client = reqwest::Client::builder()
            .user_agent("CCTV-Manager/2.0")
            .timeout(std::time::Duration::from_secs(180))
            .build()
            .map_err(|e| e.to_string())?;

        let rel: serde_json::Value = client
            .get("https://api.github.com/repos/shinchiro/mpv-winbuild-cmake/releases/latest")
            .timeout(std::time::Duration::from_secs(20))
            .send()
            .await
            .map_err(|e| format!("Không thể kết nối GitHub Releases cho mpv: {e}"))?
            .json()
            .await
            .map_err(|e| format!("Lỗi đọc danh sách bản phát hành mpv: {e}"))?;

        let assets = rel["assets"]
            .as_array()
            .ok_or_else(|| "Không tìm thấy tệp tải mpv trong bản phát hành mới nhất".to_string())?;

        // Prefer universal x86_64 build (mpv-x86_64-<date>-git-*.7z, excluding -v3 / -dev)
        let chosen = assets
            .iter()
            .find(|a| {
                let name = a["name"].as_str().unwrap_or_default();
                name.starts_with("mpv-x86_64-")
                    && !name.starts_with("mpv-x86_64-v3-")
                    && name.ends_with(".7z")
            })
            .or_else(|| {
                assets.iter().find(|a| {
                    let name = a["name"].as_str().unwrap_or_default();
                    name.starts_with("mpv-x86_64-") && name.ends_with(".7z")
                })
            })
            .ok_or_else(|| "Không tìm thấy gói mpv-x86_64-*.7z tương thích Windows".to_string())?;

        let asset_name = chosen["name"]
            .as_str()
            .unwrap_or("mpv-x86_64.7z")
            .to_string();
        let download_url = chosen["browser_download_url"]
            .as_str()
            .ok_or_else(|| "Thiếu URL tải mpv".to_string())?
            .to_string();

        emit_prog(
            25,
            &format!("Đang tải {asset_name} (~35 MB, GPU D3D11VA/NVDEC)..."),
        );

        let resp = client
            .get(&download_url)
            .send()
            .await
            .map_err(|e| format!("Lỗi tải {asset_name}: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!(
                "GitHub trả về HTTP {} khi tải {asset_name}",
                resp.status().as_u16()
            ));
        }
        let bytes = resp.bytes().await.map_err(|e| e.to_string())?;

        emit_prog(70, "Đang giải nén gói mpv portable bằng Windows tar...");
        state.media.close_all_native_mpv();

        let tmp_dir = state.app_data_dir.join("tmp_mpv_install");
        let _ = std::fs::remove_dir_all(&tmp_dir);
        std::fs::create_dir_all(&tmp_dir).map_err(|e| e.to_string())?;
        let arc_path = tmp_dir.join(&asset_name);
        std::fs::write(&arc_path, &bytes).map_err(|e| e.to_string())?;

        let dest_dir = state.app_data_dir.join("bin").join("mpv");
        let _ = std::fs::remove_dir_all(&dest_dir);
        std::fs::create_dir_all(&dest_dir).map_err(|e| e.to_string())?;

        let ap = arc_path.to_string_lossy().to_string();
        let dd = dest_dir.to_string_lossy().to_string();
        let extract_out = tokio::task::spawn_blocking(move || {
            let mut cmd = std::process::Command::new("tar");
            cmd.args(["-xf", &ap, "-C", &dd]);
            platform::apply_no_window(&mut cmd);
            cmd.output()
        })
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| format!("Lỗi chạy tar giải nén mpv: {e}"))?;

        let _ = std::fs::remove_dir_all(&tmp_dir);

        if !extract_out.status.success() {
            let stderr = String::from_utf8_lossy(&extract_out.stderr);
            return Err(format!("Giải nén {asset_name} thất bại: {stderr}"));
        }

        let mpv_exe = dest_dir.join("mpv.exe");
        if !mpv_exe.exists() {
            return Err(format!(
                "Không tìm thấy mpv.exe sau khi giải nén vào {}",
                dest_dir.display()
            ));
        }

        emit_prog(95, "Đang kiểm tra mpv.exe...");
        let ver_out = tokio::task::spawn_blocking(move || {
            let mut cmd = std::process::Command::new(&mpv_exe);
            cmd.arg("--version");
            platform::apply_no_window(&mut cmd);
            cmd.output()
        })
        .await
        .map_err(|e| e.to_string())?;

        let ver_line = ver_out
            .ok()
            .map(|o| {
                String::from_utf8_lossy(&o.stdout)
                    .lines()
                    .next()
                    .unwrap_or("mpv")
                    .trim()
                    .to_string()
            })
            .unwrap_or_else(|| "mpv".to_string());

        emit_prog(100, "Cài đặt hoàn tất!");
        Ok(format!(
            "Đã tải và cài đặt Native GPU Player ({ver_line}) thành công! Sẵn sàng phát H.265/4K 0% chuyển mã."
        ))
    }
}

#[tauri::command]
async fn open_native_mpv_player(
    state: State<'_, AppState>,
    camera_id: String,
    quality: String,
) -> Result<String, String> {
    let cams = state.db.list_cameras()?;
    let cam = cams
        .into_iter()
        .find(|c| c.id == camera_id)
        .ok_or_else(|| "Không tìm thấy camera".to_string())?;
    let _ = state.media.sync_camera_to_go2rtc(&cam).await;
    let suffix = if quality == "sd" || quality == "sub" {
        "sub"
    } else {
        "main"
    };
    let stream_name = format!("{}_{}", cam.id, suffix);
    let title = format!(
        "CCTV Manager Native H.265 (0% CPU) · {} [{}]",
        cam.name,
        if suffix == "main" { "HD" } else { "SD" }
    );
    let pid = state
        .media
        .open_native_mpv(&stream_name, &title, Some("62%x62%"), false)?;
    Ok(format!(
        "Đã mở trình phát Native GPU (mpv · PID {pid}) cho {} — Giải mã cứng H.265/4K 0% chuyển mã!",
        cam.name
    ))
}

#[tauri::command]
async fn open_native_mpv_wall(
    state: State<'_, AppState>,
    camera_ids: Vec<String>,
    quality: String,
) -> Result<String, String> {
    if camera_ids.is_empty() {
        return Err("Chưa có camera nào trên trang hiện tại".to_string());
    }
    let all_cams = state.db.list_cameras()?;
    let selected: Vec<Camera> = camera_ids
        .iter()
        .filter_map(|id| all_cams.iter().find(|c| &c.id == id).cloned())
        .take(16)
        .collect();
    if selected.is_empty() {
        return Err("Không tìm thấy camera hợp lệ để mở Native Wall".to_string());
    }

    // Close previous native wall windows so tiles never stack messily
    state.media.close_all_native_mpv();

    let count = selected.len();
    let cols = if count <= 1 {
        1
    } else if count <= 4 {
        2
    } else if count <= 9 {
        3
    } else {
        4
    };
    let rows = (count + cols - 1) / cols;
    let cell_w = 100 / cols;
    let cell_h = 100 / rows;
    let suffix = if quality == "sd" || quality == "sub" {
        "sub"
    } else {
        "main"
    };

    let mut opened = 0usize;
    for (idx, cam) in selected.iter().enumerate() {
        let _ = state.media.sync_camera_to_go2rtc(cam).await;
        let col = idx % cols;
        let row = idx / cols;
        let x_pct = col * cell_w;
        let y_pct = row * cell_h;
        let geo = format!("{cell_w}%x{cell_h}%+{x_pct}%+{y_pct}%");
        let stream_name = format!("{}_{}", cam.id, suffix);
        let title = format!("{} [Native H.265]", cam.name);
        state
            .media
            .open_native_mpv(&stream_name, &title, Some(&geo), count > 1)?;
        opened += 1;
    }

    Ok(format!(
        "Đã mở Native GPU Wall {cols}×{rows} cho {opened} camera (0% chuyển mã · D3D11VA/NVDEC)!"
    ))
}

#[tauri::command]
fn close_native_mpv_players(state: State<'_, AppState>) -> Result<String, String> {
    let closed = state.media.close_all_native_mpv();
    Ok(if closed > 0 {
        format!("Đã đóng {closed} cửa sổ trình phát Native GPU (mpv).")
    } else {
        "Không có cửa sổ Native GPU (mpv) nào đang mở.".to_string()
    })
}

#[tauri::command]
fn uninstall_media_bin(state: State<'_, AppState>, binary_name: String) -> Result<String, String> {
    let stem = binary_name.strip_suffix(".exe").unwrap_or(&binary_name);
    let allowed = ["go2rtc", "ffmpeg", "ffprobe", "mpv"];
    if !allowed.contains(&stem) {
        return Err("Tên tệp không hợp lệ".to_string());
    }
    let target_name = platform::bin_name(stem);
    if stem == "go2rtc" {
        state.media.shutdown();
    }
    if stem == "mpv" {
        state.media.close_all_native_mpv();
        let mut removed = false;
        for dir in [
            state.app_data_dir.join("bin").join("mpv"),
            std::env::current_exe()
                .ok()
                .and_then(|e| e.parent().map(|d| d.join("bin").join("mpv")))
                .unwrap_or_default(),
        ] {
            if !dir.as_os_str().is_empty() && dir.exists() {
                let _ = std::fs::remove_dir_all(&dir);
                removed = true;
            }
        }
        let p_flat = state.app_data_dir.join("bin").join(&target_name);
        if p_flat.exists() {
            let _ = std::fs::remove_file(&p_flat);
            removed = true;
        }
        return Ok(if removed {
            "Đã gỡ bỏ Plugin Native GPU Player (mpv)".to_string()
        } else {
            "mpv đang dùng từ PATH hệ thống (không nằm trong thư mục bin/mpv/ của app)".to_string()
        });
    }
    let mut removed = false;
    let p1 = state.app_data_dir.join("bin").join(&target_name);
    if p1.exists() {
        std::fs::remove_file(&p1).map_err(|e| format!("Không xóa được {target_name}: {e}"))?;
        removed = true;
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let p2 = dir.join("bin").join(&target_name);
            if p2.exists() {
                std::fs::remove_file(&p2)
                    .map_err(|e| format!("Không xóa được {target_name}: {e}"))?;
                removed = true;
            }
        }
    }
    if removed {
        Ok(format!("Đã gỡ bỏ {target_name}"))
    } else {
        Ok(format!(
            "{target_name} đang dùng từ PATH hệ thống (không nằm trong thư mục bin/ của app)"
        ))
    }
}

#[tauri::command]
fn list_nvrs(state: State<'_, AppState>) -> Result<Vec<NvrDevice>, String> {
    state.db.list_nvrs()
}

#[tauri::command]
async fn save_nvr_with_channels(
    state: State<'_, AppState>,
    mut nvr: NvrDevice,
) -> Result<NvrDevice, String> {
    if nvr.id.trim().is_empty() {
        nvr.id = format!("nvr_{}", &uuid::Uuid::new_v4().to_string()[..8]);
    }
    if nvr.created_at.trim().is_empty() {
        nvr.created_at = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    }
    let host_c = nvr.host.clone();
    let rtsp_p = nvr.rtsp_port;
    let ok = tokio::task::spawn_blocking(move || onvif::check_tcp_port(&host_c, rtsp_p, 800))
        .await
        .unwrap_or(false);
    nvr.status = if ok { "online" } else { "offline" }.to_string();
    state.db.upsert_nvr(&nvr)?;

    let existing = state.db.list_cameras().unwrap_or_default();
    let already_has_channels = existing
        .iter()
        .any(|c| c.nvr_id.as_deref() == Some(nvr.id.as_str()));

    if !already_has_channels {
        // Attempt real NVR channel auto-discovery (Hikvision ISAPI / Dahua CGI / ONVIF GetProfiles+GetStreamUri)
        let discovered_chs = drivers::discover_nvr_channels(
            &nvr.brand,
            &nvr.host,
            nvr.http_port,
            &nvr.username,
            &nvr.password,
            nvr.channel_count.min(256),
        )
        .await;
        let discovered_map: HashMap<u16, (String, Option<String>)> = discovered_chs
            .into_iter()
            .map(|(ch, name, uri)| (ch, (name, uri)))
            .collect();

        for ch in 1..=nvr.channel_count.min(256) {
            let (mut main_rtsp, sub_rtsp) = build_brand_rtsp(
                &nvr.brand,
                &nvr.host,
                nvr.rtsp_port,
                &nvr.username,
                &nvr.password,
                ch,
            );
            let mut ch_name = format!("{} · CH{:02}", nvr.name, ch);
            if let Some((real_name, maybe_uri)) = discovered_map.get(&ch) {
                if !real_name.trim().is_empty() {
                    ch_name = format!("{} · {}", nvr.name, real_name.trim());
                }
                if let Some(uri) = maybe_uri {
                    if !uri.is_empty() {
                        main_rtsp = uri.clone();
                    }
                }
            }
            let cam = Camera {
                id: format!("{}_ch{:02}", nvr.id, ch),
                name: ch_name,
                brand: nvr.brand.clone(),
                model: format!("NVR CH{ch}"),
                ip: nvr.host.clone(),
                port: nvr.rtsp_port,
                onvif_port: nvr.http_port,
                username: nvr.username.clone(),
                password: nvr.password.clone(),
                main_rtsp,
                sub_rtsp,
                use_tcp: nvr.use_tcp,
                stream_profile: "sub".to_string(),
                group_name: nvr.name.clone(),
                nvr_id: Some(nvr.id.clone()),
                channel: ch,
                recording_mode: "off".to_string(),
                ai_enabled: false,
                status: nvr.status.clone(),
                serial: String::new(),
                mac: String::new(),
                role: "normal".to_string(),
                ptz_supported: true,
                onvif_pullpoint: false,
                control_protocol: "auto".to_string(),
                created_at: Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
            };
            let _ = state.db.upsert_camera(&cam);
            let _ = state.media.sync_camera_to_go2rtc(&cam).await;
        }
    }
    Ok(nvr)
}

#[tauri::command]
fn delete_nvr(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.db.delete_nvr(&id)
}

#[tauri::command]
fn list_poe_switches(state: State<'_, AppState>) -> Vec<PoeSwitchDevice> {
    state.db.get_kv("poe_switches")
}

#[tauri::command]
async fn save_poe_switch(
    state: State<'_, AppState>,
    mut sw: PoeSwitchDevice,
) -> Result<PoeSwitchDevice, String> {
    if sw.id.trim().is_empty() {
        sw.id = format!("poe_{}", &uuid::Uuid::new_v4().to_string()[..8]);
    }
    if sw.created_at.trim().is_empty() {
        sw.created_at = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    }
    if sw.http_port == 0 {
        sw.http_port = if sw.use_https { 443 } else { 80 };
    }
    let ip_c = sw.ip.clone();
    let port_c = sw.http_port;
    let ok = tokio::task::spawn_blocking(move || onvif::check_tcp_port(&ip_c, port_c, 900))
        .await
        .unwrap_or(false);
    sw.status = if ok { "online" } else { "offline" }.to_string();

    let mut list: Vec<PoeSwitchDevice> = state.db.get_kv("poe_switches");
    if let Some(existing) = list.iter_mut().find(|x| x.id == sw.id) {
        *existing = sw.clone();
    } else {
        list.push(sw.clone());
    }
    state.db.set_kv("poe_switches", &list)?;
    Ok(sw)
}

#[tauri::command]
fn delete_poe_switch(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let mut list: Vec<PoeSwitchDevice> = state.db.get_kv("poe_switches");
    list.retain(|x| x.id != id);
    state.db.set_kv("poe_switches", &list)
}

#[tauri::command]
async fn check_poe_switches_health(state: State<'_, AppState>) -> Result<Vec<PoeSwitchDevice>, String> {
    let mut list: Vec<PoeSwitchDevice> = state.db.get_kv("poe_switches");
    let mut handles = Vec::new();
    for sw in &list {
        let ip = sw.ip.clone();
        let port = sw.http_port.max(80);
        handles.push(tokio::task::spawn_blocking(move || {
            onvif::check_tcp_port(&ip, port, 800)
        }));
    }
    for (sw, h) in list.iter_mut().zip(handles.into_iter()) {
        let ok = h.await.unwrap_or(false);
        sw.status = if ok { "online" } else { "offline" }.to_string();
    }
    let _ = state.db.set_kv("poe_switches", &list);
    Ok(list)
}

#[tauri::command]
async fn reboot_poe_switch_port(
    state: State<'_, AppState>,
    switch_id: String,
    port_no: u16,
) -> Result<String, String> {
    let list: Vec<PoeSwitchDevice> = state.db.get_kv("poe_switches");
    let sw = list
        .into_iter()
        .find(|x| x.id == switch_id)
        .ok_or_else(|| "Không tìm thấy Switch PoE".to_string())?;

    let scheme = if sw.use_https { "https" } else { "http" };
    let brand_l = sw.brand.to_lowercase();
    let client = reqwest::Client::builder()
        .danger_accept_invalid_certs(true)
        .timeout(std::time::Duration::from_secs(4))
        .build()
        .map_err(|e| e.to_string())?;

    // Try standard vendor HTTP APIs for Managed PoE Switches (Hikvision ISAPI / Dahua CGI)
    let candidates: Vec<(&str, String)> = if brand_l.contains("hik") {
        vec![
            ("PUT", format!("/ISAPI/ContentMgmt/PoE/ports/{port_no}/reboot")),
            ("POST", format!("/ISAPI/System/PoE/ports/{port_no}/reset")),
        ]
    } else if brand_l.contains("dahua") || brand_l.contains("kb") {
        vec![
            ("GET", format!("/cgi-bin/poe.cgi?action=resetPort&port={port_no}")),
            ("GET", format!("/cgi-bin/magicBox.cgi?action=resetPoEPort&channel={port_no}")),
        ]
    } else {
        Vec::new()
    };

    for (method, path) in candidates {
        let url = format!("{scheme}://{}:{}{path}", sw.ip, sw.http_port);
        let req_builder = match method {
            "PUT" => client.put(&url),
            "POST" => client.post(&url),
            _ => client.get(&url),
        };
        if let Ok(r1) = req_builder.send().await {
            if r1.status().is_success() {
                return Ok(format!(
                    "Đã gửi lệnh khởi động lại nguồn PoE cổng #{port_no} trên {} ({})",
                    sw.name, sw.ip
                ));
            }
            if r1.status().as_u16() == 401 && !sw.username.is_empty() {
                let hdr = r1
                    .headers()
                    .get("www-authenticate")
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("");
                if !hdr.is_empty() {
                    let auth = drivers::digest::build_digest_header(
                        method,
                        &path,
                        &sw.username,
                        &sw.password,
                        hdr,
                    );
                    let req2 = match method {
                        "PUT" => client.put(&url),
                        "POST" => client.post(&url),
                        _ => client.get(&url),
                    };
                    if let Ok(r2) = req2.header("Authorization", auth).send().await {
                        if r2.status().is_success() {
                            return Ok(format!(
                                "Đã gửi lệnh khởi động lại nguồn PoE cổng #{port_no} trên {} ({})",
                                sw.name, sw.ip
                            ));
                        }
                    }
                }
            }
        }
    }

    Ok(format!(
        "Switch {} ({}) dùng giao diện Web quản trị riêng — hãy bấm 'Mở Web cấu hình' để thao tác trực tiếp trên cổng PoE #{port_no}.",
        sw.name, sw.ip
    ))
}

#[tauri::command]
fn detect_ie_capabilities() -> serde_json::Value {
    platform::detect_ie_capabilities()
}

#[tauri::command]
fn open_url_in_ie_mode(url: String, mode: Option<String>) -> Result<String, String> {
    platform::open_url_in_ie_mode(&url, mode.as_deref().unwrap_or("ie_com"))
}

#[tauri::command]
fn open_ie_security_options() -> Result<String, String> {
    platform::open_ie_security_options()
}

#[tauri::command]
async fn field_scan_cctv_ports(host: String) -> Result<field_tools::PortScanReport, String> {
    field_tools::scan_cctv_ports(host).await
}

#[tauri::command]
async fn field_scan_ip_range(
    subnet_prefix: String,
    start_octet: u8,
    end_octet: u8,
) -> Result<Vec<field_tools::SubnetHostHit>, String> {
    field_tools::scan_ip_range_quick(subnet_prefix, start_octet, end_octet).await
}

#[tauri::command]
async fn field_ping_host(host: String, count: u8) -> Result<field_tools::PingTestResult, String> {
    field_tools::ping_host_stats(host, count).await
}

#[tauri::command]
fn field_export_handover(
    state: State<'_, AppState>,
    req: field_tools::HandoverReportRequest,
) -> Result<String, String> {
    let cameras = state.db.list_cameras().unwrap_or_default();
    let nvrs = state.db.list_nvrs().unwrap_or_default();
    let switches: Vec<PoeSwitchDevice> = state.db.get_kv("poe_switches");
    field_tools::export_site_handover_html(
        &state.media.app_data_dir,
        &req,
        &cameras,
        &nvrs,
        &switches,
    )
}

#[tauri::command]
async fn sadp_discover_devices(
    state: State<'_, AppState>,
    bind_ip: Option<String>,
) -> Result<Vec<sadp::SadpDevice>, String> {
    let existing: Vec<String> = state
        .db
        .list_cameras()
        .unwrap_or_default()
        .into_iter()
        .map(|c| c.ip)
        .collect();
    tokio::task::spawn_blocking(move || sadp::sadp_discover_devices(&existing, bind_ip.as_deref()))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn sadp_modify_network(req: sadp::SadpModifyNetworkRequest) -> Result<String, String> {
    sadp::sadp_modify_network(req).await
}

#[tauri::command]
async fn sadp_batch_modify_ip(
    req: sadp::SadpBatchIpRequest,
) -> Result<Vec<sadp::SadpActionOutcome>, String> {
    sadp::sadp_batch_modify_ip(req).await
}

#[tauri::command]
async fn sadp_activate_device(req: sadp::SadpActivateRequest) -> Result<String, String> {
    sadp::sadp_activate_device(req).await
}

#[tauri::command]
async fn sadp_export_reset_xml(
    state: State<'_, AppState>,
    mac: String,
    ip: String,
    serial: String,
    bind_ip: Option<String>,
) -> Result<String, String> {
    sadp::sadp_export_reset_xml(&state.media.app_data_dir, mac, ip, serial, bind_ip).await
}

#[tauri::command]
fn sadp_export_csv(
    state: State<'_, AppState>,
    devices: Vec<sadp::SadpDevice>,
) -> Result<String, String> {
    sadp::sadp_export_csv(&state.media.app_data_dir, &devices)
}

#[tauri::command]
async fn nvr_quick_action(
    state: State<'_, AppState>,
    nvr_id: String,
    action: String,
) -> Result<String, String> {
    let nvrs = state.db.list_nvrs().unwrap_or_default();
    let mut nvr = nvrs
        .into_iter()
        .find(|n| n.id == nvr_id)
        .ok_or_else(|| "Không tìm thấy đầu thu NVR/DVR".to_string())?;

    let host = nvr.host.clone();
    let http_port = nvr.http_port.max(80);
    let rtsp_port = nvr.rtsp_port.max(554);

    if action == "check" {
        let h1 = host.clone();
        let h2 = host.clone();
        let http_ok = tokio::task::spawn_blocking(move || onvif::check_tcp_port(&h1, http_port, 900))
            .await
            .unwrap_or(false);
        let rtsp_ok = tokio::task::spawn_blocking(move || onvif::check_tcp_port(&h2, rtsp_port, 900))
            .await
            .unwrap_or(false);
        let online = http_ok || rtsp_ok;
        nvr.status = if online { "online" } else { "offline" }.to_string();
        let _ = state.db.upsert_nvr(&nvr);
        return Ok(format!(
            "Đầu thu {} ({}): HTTP:{} {} · RTSP:{} {}",
            nvr.name,
            nvr.host,
            http_port,
            if http_ok { "Online" } else { "Đóng" },
            rtsp_port,
            if rtsp_ok { "Online" } else { "Đóng" }
        ));
    }

    let brand_l = nvr.brand.to_lowercase();
    let client = reqwest::Client::builder()
        .danger_accept_invalid_certs(true)
        .timeout(std::time::Duration::from_secs(5))
        .build()
        .map_err(|e| e.to_string())?;

    let now_local = Local::now();
    let isapi_time_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><Time version="2.0" xmlns="http://www.hikvision.com/ver20/XMLSchema"><timeMode>manual</timeMode><localTime>{}</localTime></Time>"#,
        now_local.format("%Y-%m-%dT%H:%M:%S+07:00")
    );
    let dahua_time = now_local.format("%Y-%m-%d%%20%H:%M:%S").to_string();

    let candidates: Vec<(&str, String, Option<String>)> = match action.as_str() {
        "sync_time" => {
            if brand_l.contains("hik") || brand_l.contains("ezviz") {
                vec![("PUT", "/ISAPI/System/time".to_string(), Some(isapi_time_xml))]
            } else if brand_l.contains("dahua") || brand_l.contains("kb") || brand_l.contains("imou") {
                vec![(
                    "GET",
                    format!("/cgi-bin/global.cgi?action=setCurrentTime&time={dahua_time}"),
                    None,
                )]
            } else {
                vec![
                    ("PUT", "/ISAPI/System/time".to_string(), Some(isapi_time_xml)),
                    (
                        "GET",
                        format!("/cgi-bin/global.cgi?action=setCurrentTime&time={dahua_time}"),
                        None,
                    ),
                ]
            }
        }
        "reboot" => {
            if brand_l.contains("hik") || brand_l.contains("ezviz") {
                vec![("PUT", "/ISAPI/System/reboot".to_string(), None)]
            } else if brand_l.contains("dahua") || brand_l.contains("kb") || brand_l.contains("imou") {
                vec![("GET", "/cgi-bin/magicBox.cgi?action=reboot".to_string(), None)]
            } else {
                vec![
                    ("PUT", "/ISAPI/System/reboot".to_string(), None),
                    ("GET", "/cgi-bin/magicBox.cgi?action=reboot".to_string(), None),
                ]
            }
        }
        _ => return Err("Hành động đầu thu không hợp lệ".to_string()),
    };

    for (method, path, body) in candidates {
        let url = format!("http://{}:{}{path}", nvr.host, http_port);
        let build_req = |auth: Option<String>| {
            let mut rb = match method {
                "PUT" => client.put(&url),
                "POST" => client.post(&url),
                _ => client.get(&url),
            };
            if let Some(ref b) = body {
                rb = rb.header("Content-Type", "application/xml").body(b.clone());
            }
            if let Some(a) = auth {
                rb = rb.header("Authorization", a);
            }
            rb
        };

        if let Ok(r1) = build_req(None).send().await {
            if r1.status().is_success() {
                return Ok(if action == "sync_time" {
                    format!(
                        "Đã đồng bộ giờ ({}) cho đầu thu {} mà KHÔNG cần mở IE!",
                        now_local.format("%H:%M:%S %d/%m/%Y"),
                        nvr.name
                    )
                } else {
                    format!("Đã gửi lệnh khởi động lại đầu thu {} (không cần IE)!", nvr.name)
                });
            }
            if r1.status().as_u16() == 401 && !nvr.username.is_empty() {
                let hdr = r1
                    .headers()
                    .get("www-authenticate")
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("");
                if !hdr.is_empty() {
                    let auth = drivers::digest::build_digest_header(
                        method,
                        &path,
                        &nvr.username,
                        &nvr.password,
                        hdr,
                    );
                    if let Ok(r2) = build_req(Some(auth)).send().await {
                        if r2.status().is_success() {
                            return Ok(if action == "sync_time" {
                                format!(
                                    "Đã đồng bộ giờ ({}) cho đầu thu {} mà KHÔNG cần mở IE!",
                                    now_local.format("%H:%M:%S %d/%m/%Y"),
                                    nvr.name
                                )
                            } else {
                                format!(
                                    "Đã gửi lệnh khởi động lại đầu thu {} (không cần IE)!",
                                    nvr.name
                                )
                            });
                        }
                    }
                }
            }
        }
    }

    Err(format!(
        "Đầu thu {} không phản hồi API chuẩn ISAPI/CGI — hãy bấm nút 'Mở bằng IE (ActiveX)' để cấu hình trực tiếp trên giao diện gốc của đầu thu.",
        nvr.name
    ))
}

#[tauri::command]
fn get_storage_config(state: State<'_, AppState>) -> StorageConfig {
    state.db.get_kv("storage_config")
}

#[tauri::command]
fn save_storage_config(state: State<'_, AppState>, config: StorageConfig) -> Result<(), String> {
    state.db.set_kv("storage_config", &config)
}

#[tauri::command]
fn get_storage_used_bytes(state: State<'_, AppState>) -> u64 {
    let cfg: StorageConfig = state.db.get_kv("storage_config");
    state.media.storage_used_bytes(&cfg)
}

#[tauri::command]
fn cleanup_storage_now(state: State<'_, AppState>) -> Result<u64, String> {
    let cfg: StorageConfig = state.db.get_kv("storage_config");
    state.media.cleanup_storage(&cfg)
}

#[tauri::command]
fn set_camera_recording(
    state: State<'_, AppState>,
    camera_id: String,
    mode: String,
) -> Result<String, String> {
    let mut cams = state.db.list_cameras()?;
    let cam = cams
        .iter_mut()
        .find(|c| c.id == camera_id)
        .ok_or_else(|| "Không tìm thấy camera".to_string())?;
    cam.recording_mode = mode.clone();
    state.db.upsert_camera(cam)?;

    if mode == "off" {
        state.media.stop_recording(&camera_id);
        Ok("Đã dừng ghi hình".to_string())
    } else {
        let cfg: StorageConfig = state.db.get_kv("storage_config");
        state.media.start_recording(cam, &cfg)
    }
}

#[tauri::command]
fn list_recordings(
    state: State<'_, AppState>,
    date_prefix: Option<String>,
    camera_id: Option<String>,
    rec_type: Option<String>,
) -> Result<Vec<RecordingSegment>, String> {
    // Rescan actual disk segments into sqlite so playback stays fresh
    let cfg: StorageConfig = state.db.get_kv("storage_config");
    let cams = state.db.list_cameras().unwrap_or_default();
    let disk_segs = state.media.scan_recording_files(&cfg, &cams);
    for seg in disk_segs {
        let _ = state.db.insert_recording(&seg);
    }
    state
        .db
        .list_recordings(date_prefix.as_deref(), camera_id.as_deref(), rec_type.as_deref())
}

#[tauri::command]
fn toggle_recording_lock(state: State<'_, AppState>, id: String, locked: bool) -> Result<(), String> {
    state.db.toggle_recording_lock(&id, locked)
}

#[tauri::command]
async fn export_evidence_clip(
    state: State<'_, AppState>,
    file_path: String,
    start_sec: u32,
    end_sec: Option<u32>,
    privacy_blur: bool,
) -> Result<ExportClipResult, String> {
    let cfg: StorageConfig = state.db.get_kv("storage_config");
    let media = state.media.clone();
    tokio::task::spawn_blocking(move || {
        media.export_clip(&file_path, start_sec, end_sec, privacy_blur, &cfg)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn list_camera_sd_recordings(
    state: State<'_, AppState>,
    camera_id: Option<String>,
    date_prefix: String,
) -> Result<Vec<SdRecordingItem>, String> {
    let cams = state.db.list_cameras()?;
    let target_cams: Vec<Camera> = match camera_id.as_deref() {
        Some(cid) if !cid.is_empty() && cid != "all" => {
            cams.into_iter().filter(|c| c.id == cid).collect()
        }
        _ => cams,
    };
    if target_cams.is_empty() {
        return Ok(Vec::new());
    }

    let mut handles = Vec::new();
    for cam in target_cams {
        let dir = state.app_data_dir.clone();
        let date = date_prefix.clone();
        handles.push(tokio::spawn(async move {
            drivers::sd_playback::query_camera_sd_records(&dir, &cam, &date).await
        }));
    }

    let mut all_items = Vec::new();
    let mut first_err: Option<String> = None;
    for h in handles {
        match h.await {
            Ok(Ok(mut items)) => all_items.append(&mut items),
            Ok(Err(e)) => {
                if first_err.is_none() {
                    first_err = Some(e);
                }
            }
            Err(_) => {}
        }
    }
    all_items.sort_by(|a, b| b.start_time.cmp(&a.start_time));
    if all_items.is_empty() {
        if let Some(err) = first_err {
            return Err(err);
        }
    }
    Ok(all_items)
}

#[tauri::command]
async fn prepare_sd_playback_stream(
    state: State<'_, AppState>,
    camera_id: String,
    start_time: String,
    end_time: String,
    source_protocol: String,
    playback_uri: String,
) -> Result<String, String> {
    let cams = state.db.list_cameras()?;
    let cam = cams
        .into_iter()
        .find(|c| c.id == camera_id)
        .ok_or_else(|| "Không tìm thấy camera".to_string())?;
    let job = drivers::sd_playback::SdStreamJob {
        camera: cam,
        start_time,
        end_time,
        source_protocol,
        playback_uri,
    };
    state
        .sd_stream
        .register_stream(state.app_data_dir.clone(), state.media.clone(), job)
        .await
}

#[tauri::command]
async fn export_sd_clip(
    state: State<'_, AppState>,
    camera_id: String,
    start_time: String,
    end_time: String,
    source_protocol: String,
    playback_uri: String,
) -> Result<ExportClipResult, String> {
    let cams = state.db.list_cameras()?;
    let cam = cams
        .into_iter()
        .find(|c| c.id == camera_id)
        .ok_or_else(|| "Không tìm thấy camera".to_string())?;
    let cfg: StorageConfig = state.db.get_kv("storage_config");
    let media = state.media.clone();
    let dir = state.app_data_dir.clone();
    let job = drivers::sd_playback::SdStreamJob {
        camera: cam,
        start_time,
        end_time,
        source_protocol,
        playback_uri,
    };
    tokio::task::spawn_blocking(move || {
        drivers::sd_playback::export_sd_clip_sync(&dir, &media, &cfg, &job)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn open_folder_in_explorer(state: State<'_, AppState>, kind: String) -> Result<String, String> {
    let target = match kind.as_str() {
        "recordings" => {
            let cfg: StorageConfig = state.db.get_kv("storage_config");
            state.media.get_recordings_dir(&cfg)
        }
        "sdk" => state.media.get_sdk_dir(),
        _ => state.app_data_dir.clone(),
    };
    let _ = std::fs::create_dir_all(&target);
    platform::open_folder(&target);
    Ok(target.to_string_lossy().to_string())
}

#[tauri::command]
fn get_schedule(state: State<'_, AppState>, camera_id: String) -> ScheduleGrid {
    let all: HashMap<String, ScheduleGrid> = state.db.get_kv("schedules");
    all.get(&camera_id).cloned().unwrap_or_else(|| ScheduleGrid {
        camera_id,
        enabled: false,
        matrix: vec![vec![0u8; 24]; 7],
    })
}

#[tauri::command]
fn save_schedule(state: State<'_, AppState>, grid: ScheduleGrid) -> Result<(), String> {
    let mut all: HashMap<String, ScheduleGrid> = state.db.get_kv("schedules");
    all.insert(grid.camera_id.clone(), grid);
    state.db.set_kv("schedules", &all)
}

#[tauri::command]
fn get_camera_ai_config(state: State<'_, AppState>, camera_id: String) -> CameraAiConfig {
    let all: HashMap<String, CameraAiConfig> = state.db.get_kv("ai_configs");
    all.get(&camera_id).cloned().unwrap_or_else(|| CameraAiConfig {
        camera_id,
        ..CameraAiConfig::default()
    })
}

#[tauri::command]
fn save_camera_ai_config(state: State<'_, AppState>, cfg: CameraAiConfig) -> Result<(), String> {
    let mut all: HashMap<String, CameraAiConfig> = state.db.get_kv("ai_configs");
    all.insert(cfg.camera_id.clone(), cfg.clone());
    state.db.set_kv("ai_configs", &all)?;

    if let Ok(mut cams) = state.db.list_cameras() {
        if let Some(c) = cams.iter_mut().find(|c| c.id == cfg.camera_id) {
            c.ai_enabled = cfg.enabled;
            let _ = state.db.upsert_camera(c);
        }
    }
    Ok(())
}

#[tauri::command]
fn list_events(
    state: State<'_, AppState>,
    query: Option<String>,
    date_prefix: Option<String>,
    camera_id: Option<String>,
    event_type: Option<String>,
) -> Result<Vec<SecurityEvent>, String> {
    state.db.list_events(
        query.as_deref(),
        date_prefix.as_deref(),
        camera_id.as_deref(),
        event_type.as_deref(),
    )
}

#[tauri::command]
fn record_security_event(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    mut event: SecurityEvent,
) -> Result<SecurityEvent, String> {
    if event.id.is_empty() {
        event.id = format!("ev_{}", &uuid::Uuid::new_v4().to_string()[..8]);
    }
    if event.created_at.is_empty() {
        event.created_at = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    }
    if event.ai_feedback.is_empty() {
        event.ai_feedback = "unverified".to_string();
    }
    state.db.insert_event(&event)?;
    // Preserve pre-event ring buffer segment if active for this camera
    let storage_cfg: StorageConfig = state.db.get_kv("storage_config");
    let _ = state
        .media
        .snapshot_pre_event_clip(&event.camera_id, &storage_cfg);
    // Notify frontend so LocalAlarm (siren / Vietnamese TTS / Spot Monitor) can fire
    let _ = app.emit("security-event-triggered", &event);
    Ok(event)
}

#[tauri::command]
fn set_event_feedback(
    state: State<'_, AppState>,
    event_id: String,
    feedback: String,
) -> Result<(), String> {
    state.db.set_event_feedback(&event_id, &feedback)
}

#[tauri::command]
async fn open_spot_monitor_window(
    app: tauri::AppHandle,
    camera_id: Option<String>,
) -> Result<String, String> {
    if let Some(win) = app.get_webview_window("spot-monitor") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
        if let Some(cid) = camera_id {
            let _ = win.emit("spot-monitor-camera", cid);
        }
        return Ok("Đã chuyển màn hình Spot Monitor".to_string());
    }

    let url_path = match camera_id {
        Some(ref cid) if !cid.is_empty() => format!("index.html?spot=1&cam={cid}"),
        _ => "index.html?spot=1".to_string(),
    };
    WebviewWindowBuilder::new(&app, "spot-monitor", WebviewUrl::App(url_path.into()))
        .title("Spot Monitor · CCTV Manager")
        .inner_size(960.0, 600.0)
        .min_inner_size(480.0, 320.0)
        .resizable(true)
        .center()
        .build()
        .map_err(|e| format!("Không thể mở cửa sổ Spot Monitor: {e}"))?;
    Ok("Đã mở cửa sổ Spot Monitor (kéo sang màn hình phụ)".to_string())
}

#[tauri::command]
fn get_local_ai_plugin_status(state: State<'_, AppState>) -> LocalAiPluginStatus {
    drivers::ai_plugin::get_status(&state.app_data_dir)
}

#[tauri::command]
async fn install_local_ai_plugin(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<LocalAiPluginStatus, String> {
    let dir = state.app_data_dir.clone();
    drivers::ai_plugin::install_plugin(&dir, |pct, msg| {
        let _ = app.emit(
            "ai-plugin-progress",
            serde_json::json!({ "percent": pct, "message": msg }),
        );
    })
    .await
}

#[tauri::command]
fn uninstall_local_ai_plugin(state: State<'_, AppState>) -> Result<LocalAiPluginStatus, String> {
    drivers::ai_plugin::uninstall_plugin(&state.app_data_dir)
}

#[tauri::command]
fn open_local_ai_plugin_folder(state: State<'_, AppState>) -> Result<String, String> {
    let dir = drivers::ai_plugin::plugin_dir(&state.app_data_dir);
    platform::open_folder(&dir);
    Ok(dir.to_string_lossy().to_string())
}

#[tauri::command]
async fn run_local_ai_inference(
    state: State<'_, AppState>,
    camera_id: String,
    confidence: f32,
) -> Result<LocalAiInferenceResult, String> {
    let snap = capture_camera_snapshot(state.clone(), camera_id, true).await?;
    let data_dir = state.app_data_dir.clone();
    tokio::task::spawn_blocking(move || {
        drivers::ai_plugin::run_inference_sync(&data_dir, &snap, confidence)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn get_alert_config(state: State<'_, AppState>) -> AlertConfig {
    state.db.get_kv("alert_config")
}

#[tauri::command]
fn save_alert_config(state: State<'_, AppState>, config: AlertConfig) -> Result<(), String> {
    state.db.set_kv("alert_config", &config)
}

#[tauri::command]
async fn verify_telegram(token: String) -> Result<serde_json::Value, String> {
    integrations::verify_telegram_bot(&token).await
}

#[tauri::command]
async fn check_telegram_pair(token: String, code: String) -> Result<Option<String>, String> {
    integrations::poll_telegram_pair(&token, &code).await
}

#[tauri::command]
async fn test_telegram_send(token: String, chat_id: String, text: String) -> Result<String, String> {
    integrations::send_telegram_message(&token, &chat_id, &text).await
}

#[tauri::command]
async fn verify_gemini_key(api_key: String) -> Result<String, String> {
    integrations::verify_gemini_api_key(&api_key).await
}

#[tauri::command]
async fn analyze_camera_gemini(
    state: State<'_, AppState>,
    camera_id: String,
    snapshot_data_url: Option<String>,
) -> Result<SecurityEvent, String> {
    let alert_cfg: AlertConfig = state.db.get_kv("alert_config");
    let cams = state.db.list_cameras()?;
    let cam = cams
        .into_iter()
        .find(|c| c.id == camera_id)
        .ok_or_else(|| "Không tìm thấy camera".to_string())?;

    let analysis = integrations::analyze_frame_with_gemini(
        &alert_cfg.gemini_api_key,
        snapshot_data_url.as_deref(),
        &format!("Camera: {} ({})", cam.name, cam.ip),
    )
    .await?;

    let ev = SecurityEvent {
        id: format!("ev_{}", &uuid::Uuid::new_v4().to_string()[..8]),
        camera_id: cam.id.clone(),
        camera_name: cam.name.clone(),
        event_type: "person".to_string(),
        severity: "info".to_string(),
        confidence: 0.92,
        summary: format!("Phân tích Gemini AI · {}", cam.name),
        gemini_analysis: analysis,
        snapshot_path: snapshot_data_url.unwrap_or_default(),
        plate_number: String::new(),
        created_at: Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        acknowledged: false,
        ai_feedback: "unverified".to_string(),
    };
    state.db.insert_event(&ev)?;
    Ok(ev)
}

#[tauri::command]
fn get_webapp_config(state: State<'_, AppState>) -> WebAppConfig {
    state.db.get_kv("webapp_config")
}

#[tauri::command]
async fn get_webapp_status(state: State<'_, AppState>) -> Result<WebAppStatus, String> {
    let guard = state.webapp.lock().await;
    let cfg: WebAppConfig = state.db.get_kv("webapp_config");
    match guard.as_ref() {
        Some(h) => Ok(WebAppStatus {
            running: true,
            port: h.running_port,
            urls: detect_lan_urls(h.running_port),
        }),
        None => Ok(WebAppStatus {
            running: false,
            port: cfg.port,
            urls: detect_lan_urls(cfg.port),
        }),
    }
}

#[tauri::command]
async fn save_and_apply_webapp_config(
    state: State<'_, AppState>,
    config: WebAppConfig,
) -> Result<WebAppStatus, String> {
    state.db.set_kv("webapp_config", &config)?;
    let mut guard = state.webapp.lock().await;
    if let Some(mut handle) = guard.take() {
        if let Some(tx) = handle.shutdown_tx.take() {
            let _ = tx.send(());
        }
    }
    if config.enabled {
        let handle = start_webapp_server(
            config.clone(),
            state.db.clone(),
            state.media.clone(),
            state.quota.clone(),
        )
        .await?;
        let port = handle.running_port;
        *guard = Some(handle);
        Ok(WebAppStatus {
            running: true,
            port,
            urls: detect_lan_urls(port),
        })
    } else {
        Ok(WebAppStatus {
            running: false,
            port: config.port,
            urls: detect_lan_urls(config.port),
        })
    }
}

#[tauri::command]
fn open_url_in_browser(url: String) -> Result<(), String> {
    platform::open_url(&url).map_err(|e| format!("Không thể mở trình duyệt: {e}"))
}

#[tauri::command]
fn get_mcp_config(state: State<'_, AppState>) -> McpConfig {
    state.db.get_kv("mcp_config")
}

#[tauri::command]
async fn diagnose_vpn_status() -> Result<VpnDiagnostics, String> {
    tokio::task::spawn_blocking(integrations::diagnose_vpn_windows)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn open_windows_vpn_settings() -> Result<(), String> {
    integrations::open_windows_vpn_settings()
}

#[tauri::command]
fn get_cloud_accounts(state: State<'_, AppState>) -> CloudAccountsStore {
    state.db.get_kv("cloud_accounts")
}

#[tauri::command]
fn save_cloud_accounts(state: State<'_, AppState>, store: CloudAccountsStore) -> Result<(), String> {
    state.db.set_kv("cloud_accounts", &store)
}

#[tauri::command]
async fn connect_imou_openapi(
    state: State<'_, AppState>,
    server_host: String,
    app_id: String,
    app_secret: String,
) -> Result<String, String> {
    let key = format!("imou:{}:{}", server_host.trim(), app_id.trim());
    let host_c = server_host.clone();
    let id_c = app_id.clone();
    let sec_c = app_secret.clone();
    let tok = state
        .quota
        .get_or_refresh_token(&key, false, || async move {
            let (t, ttl) = integrations::imou_openapi_token_with_ttl(&host_c, &id_c, &sec_c).await?;
            Ok((t, host_c, ttl))
        })
        .await?;
    Ok(tok.access_token)
}

#[tauri::command]
async fn sync_imou_devices(
    state: State<'_, AppState>,
    server_host: String,
    app_id: String,
    app_secret: String,
    access_token: String,
) -> Result<Vec<CloudDeviceItem>, String> {
    let tok_key = format!("imou:{}:{}", server_host.trim(), app_id.trim());
    let sync_key = format!("imou_devs:{}:{}", server_host.trim(), app_id.trim());

    let quota_inner = state.quota.clone();
    let host = server_host.clone();
    let aid = app_id.clone();
    let asec = app_secret.clone();
    let tok_in = access_token.clone();

    state
        .quota
        .get_or_sync_devices(&sync_key, false, || async move {
            let active_tok = if !tok_in.trim().is_empty() {
                tok_in
            } else {
                quota_inner
                    .get_or_refresh_token(&tok_key, false, || {
                        let h = host.clone();
                        let i = aid.clone();
                        let s = asec.clone();
                        async move {
                            let (t, ttl) = integrations::imou_openapi_token_with_ttl(&h, &i, &s).await?;
                            Ok((t, h, ttl))
                        }
                    })
                    .await?
                    .access_token
            };
            match integrations::imou_openapi_list_devices(&host, &aid, &asec, &active_tok).await {
                Ok(list) => Ok(list),
                Err(e) if e.contains("TK1002") || e.to_lowercase().contains("token") => {
                    // Auto-retry once with fresh token
                    quota_inner.invalidate_token(&tok_key);
                    let fresh = quota_inner
                        .get_or_refresh_token(&tok_key, true, || {
                            let h = host.clone();
                            let i = aid.clone();
                            let s = asec.clone();
                            async move {
                                let (t, ttl) = integrations::imou_openapi_token_with_ttl(&h, &i, &s).await?;
                                Ok((t, h, ttl))
                            }
                        })
                        .await?;
                    integrations::imou_openapi_list_devices(&host, &aid, &asec, &fresh.access_token).await
                }
                Err(e) => Err(e),
            }
        })
        .await
}

#[tauri::command]
async fn bind_imou_device(
    state: State<'_, AppState>,
    server_host: String,
    app_id: String,
    app_secret: String,
    access_token: String,
    device_id: String,
    safety_code: String,
) -> Result<String, String> {
    let res = integrations::imou_openapi_bind_device(
        &server_host,
        &app_id,
        &app_secret,
        &access_token,
        &device_id,
        &safety_code,
    )
    .await;
    state.quota.record_api_call(false);
    if res.is_ok() {
        let sync_key = format!("imou_devs:{}:{}", server_host.trim(), app_id.trim());
        state.quota.invalidate_device_list(&sync_key);
    }
    res
}

#[tauri::command]
async fn add_imou_cloud_camera(
    state: State<'_, AppState>,
    server_host: String,
    app_id: String,
    app_secret: String,
    access_token: String,
    device_id: String,
    device_name: String,
    device_model: String,
    brand: String,
) -> Result<Camera, String> {
    let hls_key = format!("imou_hls:{}:{}:0", server_host.trim(), device_id.trim());
    let host_c = server_host.clone();
    let aid_c = app_id.clone();
    let asec_c = app_secret.clone();
    let tok_c = access_token.clone();
    let dev_c = device_id.clone();

    let (hd_url, sd_url) = state
        .quota
        .get_or_fetch_hls(&hls_key, false, || async move {
            integrations::imou_openapi_get_live_urls(&host_c, &aid_c, &asec_c, &tok_c, &dev_c, "0").await
        })
        .await?;
    let cam = Camera {
        id: format!("cloud_{}", device_id.to_lowercase().chars().take(12).collect::<String>()),
        name: if device_name.trim().is_empty() {
            format!("{} Cloud {}", brand, device_id)
        } else {
            format!("{} (Cloud)", device_name.trim())
        },
        brand: if brand.trim().is_empty() { "IMOU".to_string() } else { brand },
        model: if device_model.trim().is_empty() { "Cloud HLS".to_string() } else { device_model },
        ip: server_host,
        port: 443,
        onvif_port: 443,
        username: String::new(),
        password: String::new(),
        main_rtsp: hd_url,
        sub_rtsp: sd_url,
        use_tcp: true,
        stream_profile: "sub".to_string(),
        group_name: "Cloud Online".to_string(),
        nvr_id: None,
        channel: 1,
        recording_mode: "off".to_string(),
        ai_enabled: false,
        status: "online".to_string(),
        serial: device_id,
        mac: String::new(),
        role: "normal".to_string(),
        ptz_supported: false,
        onvif_pullpoint: false,
        control_protocol: "auto".to_string(),
        created_at: Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
    };
    state.db.upsert_camera(&cam)?;
    let _ = state.media.sync_camera_to_go2rtc(&cam).await;
    Ok(cam)
}

#[tauri::command]
async fn connect_ezviz_openapi(
    state: State<'_, AppState>,
    server_host: String,
    app_key: String,
    app_secret: String,
) -> Result<(String, String), String> {
    let key = format!("ezviz:{}", app_key.trim());
    let host_c = server_host.clone();
    let ak_c = app_key.clone();
    let sec_c = app_secret.clone();
    let tok = state
        .quota
        .get_or_refresh_token(&key, false, || async move {
            integrations::ezviz_openapi_token(&host_c, &ak_c, &sec_c).await
        })
        .await?;
    Ok((tok.access_token, tok.area_domain))
}

#[tauri::command]
async fn bind_ezviz_device(
    state: State<'_, AppState>,
    server_host: String,
    access_token: String,
    device_serial: String,
    validate_code: String,
) -> Result<String, String> {
    let res = integrations::ezviz_openapi_bind_device(
        &server_host,
        &access_token,
        &device_serial,
        &validate_code,
    )
    .await;
    state.quota.record_api_call(false);
    if res.is_ok() {
        state
            .quota
            .invalidate_device_list(&format!("ezviz_devs:{}", server_host.trim()));
    }
    res
}

#[tauri::command]
async fn sync_ezviz_devices(
    state: State<'_, AppState>,
    server_host: String,
    access_token: String,
) -> Result<Vec<CloudDeviceItem>, String> {
    let sync_key = format!("ezviz_devs:{}", server_host.trim());
    let h = server_host.clone();
    let t = access_token.clone();
    state
        .quota
        .get_or_sync_devices(&sync_key, false, || async move {
            integrations::ezviz_openapi_list_devices(&h, &t).await
        })
        .await
}

#[tauri::command]
async fn add_ezviz_cloud_camera(
    state: State<'_, AppState>,
    server_host: String,
    access_token: String,
    device_serial: String,
    device_name: String,
    device_model: String,
    verify_code: String,
) -> Result<Camera, String> {
    let hls_key = format!("ezviz_hls:{}:1", device_serial.trim());
    let h = server_host.clone();
    let t = access_token.clone();
    let d = device_serial.clone();
    let v = verify_code.clone();
    let (hd_url, sd_url) = state
        .quota
        .get_or_fetch_hls(&hls_key, false, || async move {
            integrations::ezviz_openapi_get_live_url(&h, &t, &d, 1, &v).await
        })
        .await?;
    let cam = Camera {
        id: format!("ezviz_{}", device_serial.to_lowercase().chars().take(12).collect::<String>()),
        name: if device_name.trim().is_empty() {
            format!("EZVIZ {}", device_serial)
        } else {
            format!("{} (Cloud)", device_name.trim())
        },
        brand: "EZVIZ".to_string(),
        model: if device_model.trim().is_empty() { "EZVIZ Cloud".to_string() } else { device_model },
        ip: server_host,
        port: 443,
        onvif_port: 443,
        username: String::new(),
        password: String::new(),
        main_rtsp: hd_url,
        sub_rtsp: sd_url,
        use_tcp: true,
        stream_profile: "sub".to_string(),
        group_name: "Cloud Online".to_string(),
        nvr_id: None,
        channel: 1,
        recording_mode: "off".to_string(),
        ai_enabled: false,
        status: "online".to_string(),
        serial: device_serial,
        mac: String::new(),
        role: "normal".to_string(),
        ptz_supported: false,
        onvif_pullpoint: false,
        control_protocol: "auto".to_string(),
        created_at: Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
    };
    state.db.upsert_camera(&cam)?;
    let _ = state.media.sync_camera_to_go2rtc(&cam).await;
    Ok(cam)
}

#[tauri::command]
async fn connect_hik_openapi(
    state: State<'_, AppState>,
    server_host: String,
    app_key: String,
    secret_key: String,
) -> Result<(String, String), String> {
    let key = format!("hik:{}", app_key.trim());
    let h = server_host.clone();
    let ak = app_key.clone();
    let sk = secret_key.clone();
    let tok = state
        .quota
        .get_or_refresh_token(&key, false, || async move {
            integrations::hik_openapi_token(&h, &ak, &sk).await
        })
        .await?;
    Ok((tok.access_token, tok.area_domain))
}

#[tauri::command]
async fn sync_hik_devices(
    state: State<'_, AppState>,
    server_host: String,
    access_token: String,
) -> Result<Vec<CloudDeviceItem>, String> {
    let sync_key = format!("hik_devs:{}", server_host.trim());
    let h = server_host.clone();
    let t = access_token.clone();
    state
        .quota
        .get_or_sync_devices(&sync_key, false, || async move {
            integrations::hik_openapi_list_devices(&h, &t).await
        })
        .await
}

#[tauri::command]
async fn add_hik_cloud_camera(
    state: State<'_, AppState>,
    server_host: String,
    access_token: String,
    device_id: String,
    device_name: String,
    device_model: String,
) -> Result<Camera, String> {
    let hls_key = format!("hik_hls:{}", device_id.trim());
    let h = server_host.clone();
    let t = access_token.clone();
    let d = device_id.clone();
    let (hd_url, sd_url) = state
        .quota
        .get_or_fetch_hls(&hls_key, false, || async move {
            integrations::hik_openapi_get_live_url(&h, &t, &d).await
        })
        .await?;
    let cam = Camera {
        id: format!("hikc_{}", device_id.to_lowercase().chars().take(12).collect::<String>()),
        name: if device_name.trim().is_empty() {
            format!("Hikvision {}", device_id)
        } else {
            format!("{} (Cloud)", device_name.trim())
        },
        brand: "Hikvision".to_string(),
        model: if device_model.trim().is_empty() { "Hik-Connect Cloud".to_string() } else { device_model },
        ip: server_host,
        port: 443,
        onvif_port: 443,
        username: String::new(),
        password: String::new(),
        main_rtsp: hd_url,
        sub_rtsp: sd_url,
        use_tcp: true,
        stream_profile: "sub".to_string(),
        group_name: "Cloud Online".to_string(),
        nvr_id: None,
        channel: 1,
        recording_mode: "off".to_string(),
        ai_enabled: false,
        status: "online".to_string(),
        serial: device_id,
        mac: String::new(),
        role: "normal".to_string(),
        ptz_supported: false,
        onvif_pullpoint: false,
        control_protocol: "auto".to_string(),
        created_at: Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
    };
    state.db.upsert_camera(&cam)?;
    let _ = state.media.sync_camera_to_go2rtc(&cam).await;
    Ok(cam)
}

#[tauri::command]
fn get_cloud_quota_stats(state: State<'_, AppState>) -> CloudQuotaStats {
    state.quota.get_stats()
}

#[tauri::command]
fn clear_cloud_caches(state: State<'_, AppState>) -> CloudQuotaStats {
    state.quota.clear_all_caches();
    state.quota.get_stats()
}

#[tauri::command]
fn get_webhook_config(state: State<'_, AppState>) -> WebhookConfig {
    state.db.get_kv("webhook_config")
}

#[tauri::command]
fn save_webhook_config(state: State<'_, AppState>, config: WebhookConfig) -> Result<(), String> {
    state.db.set_kv("webhook_config", &config)
}

#[tauri::command]
fn simulate_test_webhook(
    state: State<'_, AppState>,
    provider: String,
    msg_id: Option<String>,
) -> Result<String, String> {
    let cfg: WebhookConfig = state.db.get_kv("webhook_config");
    let mid = msg_id.unwrap_or_else(|| format!("test_{}", &uuid::Uuid::new_v4().to_string()[..8]));
    let payload = serde_json::json!({
        "msgId": mid,
        "deviceId": "TEST-CAM-01",
        "msgType": "human",
        "summary": format!("Kiểm thử Webhook {} (Phát hiện người · 0 tốn quota polling)", provider.to_uppercase())
    })
    .to_string();
    let (code, body) = state.quota.ingest_webhook(
        &provider,
        if cfg.secret.is_empty() { None } else { Some(cfg.secret.as_str()) },
        &payload,
    );
    if code == 200 {
        Ok(body)
    } else {
        Err(format!("Webhook trả về HTTP {code}: {body}"))
    }
}

#[tauri::command]
async fn save_and_apply_mcp_config(state: State<'_, AppState>, config: McpConfig) -> Result<bool, String> {
    state.db.set_kv("mcp_config", &config)?;
    let mut guard = state.mcp.lock().await;
    if let Some(mut handle) = guard.take() {
        if let Some(tx) = handle.shutdown_tx.take() {
            let _ = tx.send(());
        }
    }
    if config.enabled {
        let handle = start_mcp_http_server(config, state.db.clone(), state.media.clone()).await?;
        *guard = Some(handle);
        Ok(true)
    } else {
        Ok(false)
    }
}

#[tauri::command]
fn list_emaps(state: State<'_, AppState>) -> Result<Vec<EMapFloor>, String> {
    state.db.list_emaps()
}

#[tauri::command]
fn save_emap(state: State<'_, AppState>, mut floor: EMapFloor) -> Result<EMapFloor, String> {
    if floor.id.is_empty() {
        floor.id = format!("map_{}", &uuid::Uuid::new_v4().to_string()[..8]);
    }
    state.db.upsert_emap(&floor)?;
    Ok(floor)
}

#[tauri::command]
fn delete_emap(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.db.delete_emap(&id)
}

#[tauri::command]
fn get_parking_config(state: State<'_, AppState>) -> ParkingConfig {
    state.db.get_kv("parking_config")
}

#[tauri::command]
fn save_parking_config(state: State<'_, AppState>, config: ParkingConfig) -> Result<(), String> {
    state.db.set_kv("parking_config", &config)
}

#[tauri::command]
fn list_parking_sessions(state: State<'_, AppState>) -> Result<Vec<ParkingSession>, String> {
    state.db.list_parking_sessions()
}

#[tauri::command]
fn save_parking_session(state: State<'_, AppState>, mut session: ParkingSession) -> Result<ParkingSession, String> {
    if session.id.is_empty() {
        session.id = format!("pk_{}", &uuid::Uuid::new_v4().to_string()[..8]);
    }
    if session.entry_time.is_empty() {
        session.entry_time = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    }
    state.db.upsert_parking_session(&session)?;
    Ok(session)
}

#[tauri::command]
fn get_app_settings(state: State<'_, AppState>) -> AppSettings {
    state.db.get_kv("app_settings")
}

#[tauri::command]
fn save_app_settings(state: State<'_, AppState>, settings: AppSettings) -> Result<(), String> {
    state.media.set_custom_paths(
        settings.custom_ffmpeg_path.clone(),
        settings.custom_go2rtc_path.clone(),
    );
    let _ = integrations::apply_windows_autostart(settings.launch_at_startup);
    state.db.set_kv("app_settings", &settings)
}

#[tauri::command]
fn hide_to_tray(app: tauri::AppHandle) -> Result<(), String> {
    if let Some(win) = app.get_webview_window("main") {
        win.hide().map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
fn exit_app_now(app: tauri::AppHandle, state: State<'_, AppState>) {
    state.media.shutdown();
    app.exit(0);
}

#[tauri::command]
fn get_edition_profile(state: State<'_, AppState>) -> EditionProfile {
    state.edition.clone()
}

#[tauri::command]
async fn build_edition_package(
    state: State<'_, AppState>,
    edition: String,
    lock_edition: bool,
    include_cameras: bool,
    create_zip: bool,
) -> Result<EditionBuildResult, String> {
    let norm = match edition.to_lowercase().as_str() {
        "operator" => "operator",
        "manager" => "manager",
        "admin" | "administrator" => "admin",
        _ => return Err("Phiên bản không hợp lệ (chọn operator, manager hoặc admin)".to_string()),
    };
    let (folder_suffix, label, desc_lines) = match norm {
        "operator" => (
            "Operator",
            "Operator (Chỉ xem)",
            "Chế độ Operator (Chỉ xem): Chỉ mở màn hình Giám sát trực tiếp, tự động tắt PTZ, Xem lại, Ghi hình, AI, Cloud & Cài đặt. Siêu gọn nhẹ (không kèm FFmpeg/SDK).",
        ),
        "manager" => (
            "Manager",
            "Manager (Xem lại & PTZ)",
            "Chế độ Manager (Quản lý vận hành): Mở Giám sát, Điều khiển PTZ, Đàm thoại 2 chiều, Xem lại (Thẻ nhớ SD & PC), E-Map & Báo cáo. Tự động tắt Cấu hình Camera/Hệ thống/Plugin.",
        ),
        _ => (
            "Administrator",
            "Administrator (Đầy đủ)",
            "Chế độ Administrator (Quản trị cao nhất): Mở đầy đủ toàn bộ tính năng quản trị, cấu hình Camera/NVR, Ghi hình 7x24, AI, Cảnh báo, MCP/VPN, Plugin & Tạo phiên bản.",
        ),
    };

    let cur_exe = std::env::current_exe().map_err(|e| format!("Không xác định được tệp chạy hiện tại: {e}"))?;
    let exe_dir = cur_exe
        .parent()
        .ok_or_else(|| "Không xác định được thư mục chứa ứng dụng".to_string())?
        .to_path_buf();

    let base_out = directories::UserDirs::new()
        .and_then(|u| u.desktop_dir().map(|p| p.to_path_buf()))
        .unwrap_or_else(|| state.app_data_dir.join("editions"));
    let out_dir = base_out.join(format!("CCTV-Manager-{folder_suffix}"));
    let _ = std::fs::remove_dir_all(&out_dir);
    std::fs::create_dir_all(out_dir.join("bin")).map_err(|e| format!("Không tạo được thư mục xuất: {e}"))?;

    let mut file_count = 0usize;
    let mut total_bytes = 0u64;
    let mut copy_and_count = |src: &std::path::Path, dst: &std::path::Path| -> Result<(), String> {
        if src.exists() {
            std::fs::copy(src, dst).map_err(|e| format!("Lỗi sao chép {}: {e}", src.display()))?;
            platform::ensure_executable(dst);
            if let Ok(m) = std::fs::metadata(dst) {
                total_bytes += m.len();
            }
            file_count += 1;
        }
        Ok(())
    };

    // 1. Copy main executable + icon
    let exe_name = cur_exe
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("CCTV-Manager.exe");
    copy_and_count(&cur_exe, &out_dir.join(exe_name))?;
    let icon_src = exe_dir.join("icon.ico");
    if icon_src.exists() {
        let _ = copy_and_count(&icon_src, &out_dir.join("icon.ico"));
    }

    // 2. Trim companion binaries cleanly per Edition
    // Operator only needs go2rtc (ultra-lightweight view-only package!)
    // Manager & Admin also get ffmpeg, ffprobe & cctv-driver-worker for SD playback & MP4 export
    let needed_bins: Vec<&str> = if norm == "operator" {
        vec!["go2rtc"]
    } else {
        vec!["go2rtc", "ffmpeg", "ffprobe", "cctv-driver-worker"]
    };
    for stem in needed_bins {
        let bname = platform::bin_name(stem);
        let candidate = state
            .media
            .resolve_binary(&bname)
            .or_else(|| {
                let p = exe_dir.join("bin").join(&bname);
                p.exists().then_some(p)
            })
            .or_else(|| {
                let p = state.app_data_dir.join("bin").join(&bname);
                p.exists().then_some(p)
            });
        if let Some(src) = candidate {
            let _ = copy_and_count(&src, &out_dir.join("bin").join(&bname));
        }
    }

    // 3. Write edition.json profile right next to the executable
    let edition_json = serde_json::to_string_pretty(&EditionProfile {
        edition: norm.to_string(),
        locked: lock_edition,
        label: label.to_string(),
    })
    .map_err(|e| e.to_string())?;
    let ed_path = out_dir.join("edition.json");
    std::fs::write(&ed_path, &edition_json).map_err(|e| e.to_string())?;
    total_bytes += edition_json.len() as u64;
    file_count += 1;

    // 4. Optional pre-seeded camera list (cameras_seed.json) for 0-setup deployment
    if include_cameras {
        let seed = serde_json::json!({
            "format": "cctv-manager-seed-v1",
            "edition": norm,
            "cameras": state.db.list_cameras().unwrap_or_default(),
            "nvrs": state.db.list_nvrs().unwrap_or_default(),
        });
        let seed_txt = serde_json::to_string_pretty(&seed).unwrap_or_default();
        std::fs::write(out_dir.join("cameras_seed.json"), &seed_txt).map_err(|e| e.to_string())?;
        total_bytes += seed_txt.len() as u64;
        file_count += 1;
    }

    // 5. Write quick README
    let readme = format!(
        "CCTV Manager - Phien ban {label}\n==========================================\n{desc_lines}\n\nKhoa cung phien ban: {}\nKem san danh sach camera: {}\nHe dieu hanh dong goi: {}\n",
        if lock_edition { "Co" } else { "Khong (cho phep chuyen bang PIN Admin)" },
        if include_cameras { "Co (tu nap lan chay dau)" } else { "Khong" },
        platform::os_arch_tag()
    );
    std::fs::write(out_dir.join("README_PHIEN_BAN.txt"), &readme).map_err(|e| e.to_string())?;
    file_count += 1;

    // 6. Optional ZIP archive creation
    let zip_path = if create_zip {
        let zp = base_out.join(format!("CCTV-Manager-{folder_suffix}.zip"));
        let _ = std::fs::remove_file(&zp);
        let src_str = out_dir.to_string_lossy().to_string();
        let zp_str = zp.to_string_lossy().to_string();
        let ok = tokio::task::spawn_blocking(move || {
            #[cfg(target_os = "windows")]
            {
                let mut cmd = std::process::Command::new("powershell");
                cmd.args([
                    "-NoProfile",
                    "-Command",
                    &format!("Compress-Archive -Path '{src_str}\\*' -DestinationPath '{zp_str}' -Force"),
                ]);
                platform::apply_no_window(&mut cmd);
                cmd.status().map(|s| s.success()).unwrap_or(false)
            }
            #[cfg(not(target_os = "windows"))]
            {
                std::process::Command::new("zip")
                    .args(["-r", &zp_str, "."])
                    .current_dir(&src_str)
                    .status()
                    .map(|s| s.success())
                    .unwrap_or(false)
            }
        })
        .await
        .unwrap_or(false);
        if ok && zp.exists() {
            Some(zp.to_string_lossy().to_string())
        } else {
            None
        }
    } else {
        None
    };

    platform::open_folder(&out_dir);
    let size_mb = (total_bytes as f64) / 1024.0 / 1024.0;
    Ok(EditionBuildResult {
        edition: norm.to_string(),
        output_dir: out_dir.to_string_lossy().to_string(),
        zip_path: zip_path.clone(),
        size_mb,
        file_count,
        message: format!(
            "Đã tạo gói phiên bản {label} ({:.1} MB, {file_count} tệp){}",
            size_mb,
            if zip_path.is_some() { " + tệp .zip trên Desktop!" } else { " trên Desktop!" }
        ),
    })
}

#[tauri::command]
fn db_integrity_check(state: State<'_, AppState>) -> Result<String, String> {
    state.db.integrity_check()
}

#[tauri::command]
fn export_backup_json(state: State<'_, AppState>) -> Result<String, String> {
    let payload = serde_json::json!({
        "format": "cctv-super-tauri-v2",
        "exported_at": Local::now().to_rfc3339(),
        "cameras": state.db.list_cameras().unwrap_or_default(),
        "nvrs": state.db.list_nvrs().unwrap_or_default(),
        "poe_switches": state.db.get_kv::<Vec<PoeSwitchDevice>>("poe_switches"),
        "storage_config": state.db.get_kv::<StorageConfig>("storage_config"),
        "alert_config": state.db.get_kv::<AlertConfig>("alert_config"),
        "mcp_config": state.db.get_kv::<McpConfig>("mcp_config"),
        "parking_config": state.db.get_kv::<ParkingConfig>("parking_config"),
        "app_settings": state.db.get_kv::<AppSettings>("app_settings"),
        "emaps": state.db.list_emaps().unwrap_or_default(),
    });
    serde_json::to_string_pretty(&payload).map_err(|e| e.to_string())
}

#[tauri::command]
fn import_backup_json(state: State<'_, AppState>, json_str: String) -> Result<String, String> {
    let val: serde_json::Value = serde_json::from_str(&json_str).map_err(|e| format!("JSON lỗi: {e}"))?;
    let mut restored_cams = 0usize;
    if let Some(cams) = val["cameras"].as_array() {
        for c in cams {
            if let Ok(cam) = serde_json::from_value::<Camera>(c.clone()) {
                let _ = state.db.upsert_camera(&cam);
                restored_cams += 1;
            }
        }
    }
    if let Some(nvrs) = val["nvrs"].as_array() {
        for n in nvrs {
            if let Ok(nvr) = serde_json::from_value::<NvrDevice>(n.clone()) {
                let _ = state.db.upsert_nvr(&nvr);
            }
        }
    }
    if let Ok(sws) = serde_json::from_value::<Vec<PoeSwitchDevice>>(val["poe_switches"].clone()) {
        let _ = state.db.set_kv("poe_switches", &sws);
    }
    if let Ok(sc) = serde_json::from_value::<StorageConfig>(val["storage_config"].clone()) {
        let _ = state.db.set_kv("storage_config", &sc);
    }
    if let Ok(ac) = serde_json::from_value::<AlertConfig>(val["alert_config"].clone()) {
        let _ = state.db.set_kv("alert_config", &ac);
    }
    if let Ok(mc) = serde_json::from_value::<McpConfig>(val["mcp_config"].clone()) {
        let _ = state.db.set_kv("mcp_config", &mc);
    }
    if let Ok(pc) = serde_json::from_value::<ParkingConfig>(val["parking_config"].clone()) {
        let _ = state.db.set_kv("parking_config", &pc);
    }
    if let Ok(st) = serde_json::from_value::<AppSettings>(val["app_settings"].clone()) {
        let _ = state.db.set_kv("app_settings", &st);
    }
    Ok(format!("Khôi phục thành công {restored_cams} camera và cấu hình hệ thống"))
}

fn build_brand_rtsp(
    brand: &str,
    host: &str,
    port: u16,
    user: &str,
    pass: &str,
    ch: u16,
) -> (String, String) {
    let auth = if !user.is_empty() {
        format!("{user}:{pass}@")
    } else {
        String::new()
    };
    match brand.to_lowercase().as_str() {
        "hikvision" | "hilook" => (
            format!("rtsp://{auth}{host}:{port}/Streaming/Channels/{ch}01"),
            format!("rtsp://{auth}{host}:{port}/Streaming/Channels/{ch}02"),
        ),
        "dahua" | "imou" | "kbvision" => (
            format!("rtsp://{auth}{host}:{port}/cam/realmonitor?channel={ch}&subtype=0"),
            format!("rtsp://{auth}{host}:{port}/cam/realmonitor?channel={ch}&subtype=1"),
        ),
        "ezviz" => (
            format!("rtsp://{auth}{host}:{port}/h264/ch{ch}/main/av_stream"),
            format!("rtsp://{auth}{host}:{port}/h264/ch{ch}/sub/av_stream"),
        ),
        "danale" | "zesic" | "j-tech" | "zosi" | "hi3510" => (
            format!("rtsp://{auth}{host}:{port}/11"),
            format!("rtsp://{auth}{host}:{port}/12"),
        ),
        "xmeye" | "dvrip" | "icsee" => {
            let p = if port == 554 { 34567 } else { port };
            let ch0 = ch.saturating_sub(1);
            (
                format!("dvrip://{auth}{host}:{p}?channel={ch0}&subtype=0"),
                format!("dvrip://{auth}{host}:{p}?channel={ch0}&subtype=1"),
            )
        }
        "tapo" => (
            format!("rtsp://{auth}{host}:{port}/stream1"),
            format!("rtsp://{auth}{host}:{port}/stream2"),
        ),
        "uniview" => (
            format!("rtsp://{auth}{host}:{port}/unicast/c{ch}/s0/live"),
            format!("rtsp://{auth}{host}:{port}/unicast/c{ch}/s1/live"),
        ),
        _ => (
            format!("rtsp://{auth}{host}:{port}/stream1"),
            format!("rtsp://{auth}{host}:{port}/stream2"),
        ),
    }
}

fn load_startup_edition() -> EditionProfile {
    // 1. CLI override: --edition=operator | --edition=manager | --edition=admin
    for arg in std::env::args() {
        if let Some(val) = arg.strip_prefix("--edition=") {
            let norm = val.trim().to_lowercase();
            if matches!(norm.as_str(), "operator" | "manager" | "admin") {
                let label = match norm.as_str() {
                    "operator" => "Operator (Chỉ xem)",
                    "manager" => "Manager (Xem lại & PTZ)",
                    _ => "Administrator (Đầy đủ)",
                };
                return EditionProfile {
                    edition: norm,
                    locked: false,
                    label: label.to_string(),
                };
            }
        }
    }
    // 2. edition.json alongside executable
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let p = dir.join("edition.json");
            if let Ok(txt) = std::fs::read_to_string(&p) {
                if let Ok(prof) = serde_json::from_str::<EditionProfile>(&txt) {
                    return prof;
                }
            }
        }
    }
    EditionProfile::default()
}

fn seed_cameras_if_empty(db: &Database) {
    if !db.list_cameras().unwrap_or_default().is_empty() {
        return;
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let p = dir.join("cameras_seed.json");
            if let Ok(txt) = std::fs::read_to_string(&p) {
                if let Ok(val) = serde_json::from_str::<serde_json::Value>(&txt) {
                    if let Some(cams) = val["cameras"].as_array() {
                        for c in cams {
                            if let Ok(cam) = serde_json::from_value::<Camera>(c.clone()) {
                                let _ = db.upsert_camera(&cam);
                            }
                        }
                    }
                    if let Some(nvrs) = val["nvrs"].as_array() {
                        for n in nvrs {
                            if let Ok(nvr) = serde_json::from_value::<NvrDevice>(n.clone()) {
                                let _ = db.upsert_nvr(&nvr);
                            }
                        }
                    }
                }
            }
        }
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let data_dir = directories::ProjectDirs::from("vn", "local", "cctv-super-tauri")
        .map(|d| d.data_local_dir().to_path_buf())
        .unwrap_or_else(|| PathBuf::from("./cctv_data"));

    let db = Arc::new(Database::open(&data_dir).expect("Failed to initialize SQLite database"));
    seed_cameras_if_empty(&db);
    let startup_edition = load_startup_edition();
    let media = Arc::new(MediaEngine::new(data_dir.clone()));

    let saved_settings: AppSettings = db.get_kv("app_settings");
    media.set_custom_paths(
        saved_settings.custom_ffmpeg_path.clone(),
        saved_settings.custom_go2rtc_path.clone(),
    );
    // Keep Windows Run registry synced with current exe path if autostart is enabled
    if saved_settings.launch_at_startup {
        let _ = integrations::apply_windows_autostart(true);
    }
    let launched_by_autostart = std::env::args().any(|a| a == "--autostart" || a == "--minimized");
    let should_start_hidden = launched_by_autostart && saved_settings.start_minimized;

    // Start go2rtc on boot if binary is present and sync saved cameras once ready
    let _ = media.start_go2rtc();
    let boot_db = db.clone();
    let boot_media = media.clone();
    let close_db = db.clone();
    let close_media = media.clone();
    let tray_media = media.clone();
    let webapp_arc = Arc::new(tokio::sync::Mutex::new(None));
    let boot_webapp = webapp_arc.clone();

    let mut sys = System::new_all();
    sys.refresh_all();

    let quota = Arc::new(cloud_quota::CloudQuotaEngine::new(db.clone()));
    let boot_quota = quota.clone();

    let app_state = AppState {
        db,
        media: media.clone(),
        sys: Mutex::new(sys),
        mcp: tokio::sync::Mutex::new(None),
        webapp: webapp_arc,
        sd_stream: drivers::sd_playback::SdStreamServer::new(),
        quota,
        edition: startup_edition.clone(),
        app_data_dir: data_dir,
    };

    tauri::Builder::default()
        .manage(app_state)
        .setup(move |app| {
            // Build native Windows System Tray icon & menu
            let show_item = MenuItem::with_id(app, "tray_show", "Mở CCTV Manager", true, None::<&str>)?;
            let hide_item = MenuItem::with_id(app, "tray_hide", "Thu nhỏ vào thanh hệ thống", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "tray_quit", "Thoát hoàn toàn", true, None::<&str>)?;
            let tray_menu = Menu::with_items(app, &[&show_item, &hide_item, &quit_item])?;

            let mut tray_builder = TrayIconBuilder::with_id("main-tray")
                .menu(&tray_menu)
                .tooltip("CCTV Manager")
                .show_menu_on_left_click(false)
                .on_menu_event(move |app_handle, event| match event.id.as_ref() {
                    "tray_show" => {
                        if let Some(w) = app_handle.get_webview_window("main") {
                            let _ = w.unminimize();
                            let _ = w.show();
                            let _ = w.set_focus();
                        }
                    }
                    "tray_hide" => {
                        if let Some(w) = app_handle.get_webview_window("main") {
                            let _ = w.hide();
                        }
                    }
                    "tray_quit" => {
                        tray_media.shutdown();
                        app_handle.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        let app_handle = tray.app_handle();
                        if let Some(w) = app_handle.get_webview_window("main") {
                            let _ = w.unminimize();
                            let _ = w.show();
                            let _ = w.set_focus();
                        }
                    }
                });

            if let Some(icon) = app.default_window_icon() {
                tray_builder = tray_builder.icon(icon.clone());
            }
            let _ = tray_builder.build(app);

            // Update window title with Edition badge if running Operator or Manager build
            if startup_edition.edition != "admin" {
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.set_title(&format!("CCTV Manager · {}", startup_edition.label));
                }
            }

            // Hide to tray if launched at Windows startup with start_minimized enabled
            if should_start_hidden {
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.hide();
                }
            }

            tauri::async_runtime::spawn(async move {
                // Start Web App / Mobile PWA server automatically if enabled
                let web_cfg: WebAppConfig = boot_db.get_kv("webapp_config");
                if web_cfg.enabled {
                    if let Ok(handle) = start_webapp_server(
                        web_cfg,
                        boot_db.clone(),
                        boot_media.clone(),
                        boot_quota.clone(),
                    )
                    .await
                    {
                        *boot_webapp.lock().await = Some(handle);
                    }
                }
                tokio::time::sleep(std::time::Duration::from_millis(900)).await;
                if let Ok(cams) = boot_db.list_cameras() {
                    for cam in cams {
                        let _ = boot_media.sync_camera_to_go2rtc(&cam).await;
                    }
                }

                // Background 7x24 Recording Scheduler, Pre-Event Ring Buffer & 6h Hygiene loop (every 30s)
                let mut tick_count: u64 = 0;
                loop {
                    tick_count = tick_count.wrapping_add(1);
                    let schedules: HashMap<String, ScheduleGrid> = boot_db.get_kv("schedules");
                    let storage_cfg: StorageConfig = boot_db.get_kv("storage_config");
                    let app_cfg: AppSettings = boot_db.get_kv("app_settings");
                    let now = Local::now();
                    let day_idx = now.weekday().num_days_from_monday() as usize; // 0=Mon..6=Sun
                    let hour_idx = now.hour() as usize; // 0..23

                    if let Ok(cams) = boot_db.list_cameras() {
                        for cam in cams {
                            if let Some(grid) = schedules.get(&cam.id) {
                                if grid.enabled {
                                    let cell_mode = grid
                                        .matrix
                                        .get(day_idx)
                                        .and_then(|row| row.get(hour_idx))
                                        .copied()
                                        .unwrap_or(0);
                                    if cell_mode == 1 {
                                        if !boot_media.is_camera_recording(&cam.id) {
                                            let _ = boot_media.start_recording(&cam, &storage_cfg);
                                        }
                                    } else if cell_mode == 2 || cell_mode == 3 {
                                        let _ = boot_media.ensure_pre_event_ring(&cam, app_cfg.pre_record_sec);
                                    } else if cam.recording_mode == "off"
                                        && boot_media.is_camera_recording(&cam.id)
                                    {
                                        boot_media.stop_recording(&cam.id);
                                    }
                                }
                            } else if cam.ai_enabled && app_cfg.pre_record_sec > 0 {
                                let _ = boot_media.ensure_pre_event_ring(&cam, app_cfg.pre_record_sec);
                            }
                        }
                    }

                    // Every 60s (2 * 30s): run PoE Auto-Watchdog ping/TCP checks
                    if tick_count % 2 == 0 {
                        let _ = field_tools::run_poe_watchdog_tick(&boot_db).await;
                    }
                    // Every 6 hours (720 * 30s): truncate SQLite WAL, auto-clean old storage & heal dead CMOS clocks
                    if tick_count % 720 == 0 {
                        boot_db.wal_checkpoint_truncate();
                        let _ = boot_media.cleanup_storage(&storage_cfg);
                        let cmos_enabled: Option<bool> = boot_db.get_kv("cmos_auto_heal");
                        if cmos_enabled.unwrap_or(true) {
                            let _ = field_tools::check_and_heal_nvr_clock(&boot_db, None).await;
                        }
                    }
                    tokio::time::sleep(std::time::Duration::from_secs(30)).await;
                }
            });
            Ok(())
        })
        .on_window_event(move |win, event| match event {
            tauri::WindowEvent::CloseRequested { api, .. } => {
                let st: AppSettings = close_db.get_kv("app_settings");
                match st.close_action.as_str() {
                    "minimize_tray" => {
                        api.prevent_close();
                        let _ = win.hide();
                    }
                    "exit" => {
                        close_media.shutdown();
                    }
                    _ => {
                        // "ask" — ask the user in React UI
                        api.prevent_close();
                        let _ = win.emit("app-close-requested", ());
                    }
                }
            }
            tauri::WindowEvent::Destroyed => {
                media.shutdown();
            }
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            get_system_stats,
            get_binary_status,
            ensure_go2rtc,
            list_cameras,
            save_camera,
            delete_camera,
            check_cameras_health,
            scan_lan_onvif,
            list_network_interfaces,
            diagnose_hardware,
            probe_rtsp_stream,
            test_tcp_route,
            capture_camera_snapshot,
            control_ptz,
            auto_probe_camera_protocol,
            get_os_arch_tag,
            list_external_drivers,
            install_driver_plugin,
            open_drivers_folder,
            import_external_driver_manifest,
            delete_external_driver,
            test_external_driver,
            test_media_tool,
            open_media_bin_folder,
            install_go2rtc_plugin,
            install_mpv_plugin,
            open_native_mpv_player,
            open_native_mpv_wall,
            close_native_mpv_players,
            uninstall_media_bin,
            list_nvrs,
            save_nvr_with_channels,
            delete_nvr,
            list_poe_switches,
            save_poe_switch,
            delete_poe_switch,
            check_poe_switches_health,
            reboot_poe_switch_port,
            detect_ie_capabilities,
            open_url_in_ie_mode,
            open_ie_security_options,
            nvr_quick_action,
            field_scan_cctv_ports,
            field_scan_ip_range,
            field_ping_host,
            field_export_handover,
            sadp_discover_devices,
            sadp_modify_network,
            sadp_batch_modify_ip,
            sadp_activate_device,
            sadp_export_reset_xml,
            sadp_export_csv,
            get_storage_config,
            save_storage_config,
            get_storage_used_bytes,
            cleanup_storage_now,
            set_camera_recording,
            list_recordings,
            toggle_recording_lock,
            export_evidence_clip,
            list_camera_sd_recordings,
            prepare_sd_playback_stream,
            export_sd_clip,
            open_folder_in_explorer,
            get_schedule,
            save_schedule,
            get_camera_ai_config,
            save_camera_ai_config,
            list_events,
            record_security_event,
            set_event_feedback,
            open_spot_monitor_window,
            get_local_ai_plugin_status,
            install_local_ai_plugin,
            uninstall_local_ai_plugin,
            open_local_ai_plugin_folder,
            run_local_ai_inference,
            get_alert_config,
            save_alert_config,
            verify_telegram,
            check_telegram_pair,
            test_telegram_send,
            verify_gemini_key,
            analyze_camera_gemini,
            get_webapp_config,
            get_webapp_status,
            save_and_apply_webapp_config,
            open_url_in_browser,
            get_mcp_config,
            save_and_apply_mcp_config,
            diagnose_vpn_status,
            open_windows_vpn_settings,
            get_cloud_accounts,
            save_cloud_accounts,
            connect_imou_openapi,
            sync_imou_devices,
            bind_imou_device,
            add_imou_cloud_camera,
            connect_ezviz_openapi,
            bind_ezviz_device,
            sync_ezviz_devices,
            add_ezviz_cloud_camera,
            connect_hik_openapi,
            sync_hik_devices,
            add_hik_cloud_camera,
            get_cloud_quota_stats,
            clear_cloud_caches,
            get_webhook_config,
            save_webhook_config,
            simulate_test_webhook,
            list_emaps,
            save_emap,
            delete_emap,
            get_parking_config,
            save_parking_config,
            list_parking_sessions,
            save_parking_session,
            get_app_settings,
            save_app_settings,
            hide_to_tray,
            exit_app_now,
            get_edition_profile,
            build_edition_package,
            db_integrity_check,
            export_backup_json,
            import_backup_json,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
