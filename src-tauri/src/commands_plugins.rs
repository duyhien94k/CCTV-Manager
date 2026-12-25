//! Plugin and media-tool commands: external driver plugins, go2rtc/mpv
//! installation and native player windows. Split out of lib.rs; command
//! names and behavior are unchanged.

use crate::*;

#[tauri::command]
pub(crate) fn get_os_arch_tag() -> String {
    platform::os_arch_tag()
}

#[tauri::command]
pub(crate) fn list_external_drivers(state: State<'_, AppState>) -> Vec<ExternalDriverInfo> {
    drivers::external_plugin::list_external_drivers(&state.app_data_dir)
}

#[tauri::command]
pub(crate) async fn install_driver_plugin(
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
pub(crate) fn open_drivers_folder(state: State<'_, AppState>) -> Result<String, String> {
    let dir = drivers::external_plugin::ensure_drivers_dir(&state.app_data_dir);
    platform::open_folder(&dir);
    Ok(dir.to_string_lossy().to_string())
}

#[tauri::command]
pub(crate) fn import_external_driver_manifest(
    state: State<'_, AppState>,
    json_content: String,
) -> Result<String, String> {
    drivers::external_plugin::import_driver_manifest(&state.app_data_dir, &json_content)
}

#[tauri::command]
pub(crate) fn delete_external_driver(state: State<'_, AppState>, id: String) -> Result<String, String> {
    drivers::external_plugin::delete_external_driver(&state.app_data_dir, &id)
}

#[tauri::command]
pub(crate) async fn test_external_driver(
    state: State<'_, AppState>,
    id: String,
) -> Result<PluginHealthResult, String> {
    let dir = state.app_data_dir.clone();
    tokio::task::spawn_blocking(move || drivers::external_plugin::ping_external_driver(&dir, &id))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub(crate) async fn test_media_tool(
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
pub(crate) fn open_media_bin_folder(state: State<'_, AppState>) -> Result<String, String> {
    let dir = state.app_data_dir.join("bin");
    let _ = std::fs::create_dir_all(&dir);
    platform::open_folder(&dir);
    Ok(dir.to_string_lossy().to_string())
}

#[tauri::command]
pub(crate) async fn install_go2rtc_plugin(state: State<'_, AppState>) -> Result<String, String> {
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
pub(crate) async fn install_mpv_plugin(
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
pub(crate) async fn open_native_mpv_player(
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
pub(crate) async fn open_native_mpv_wall(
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
pub(crate) fn close_native_mpv_players(state: State<'_, AppState>) -> Result<String, String> {
    let closed = state.media.close_all_native_mpv();
    Ok(if closed > 0 {
        format!("Đã đóng {closed} cửa sổ trình phát Native GPU (mpv).")
    } else {
        "Không có cửa sổ Native GPU (mpv) nào đang mở.".to_string()
    })
}

#[tauri::command]
pub(crate) fn uninstall_media_bin(state: State<'_, AppState>, binary_name: String) -> Result<String, String> {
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

