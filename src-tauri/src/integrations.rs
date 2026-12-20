use crate::models::{CloudDeviceItem, HardwareDiagnostics, NetworkInterfaceInfo, VpnDiagnostics};
use crate::platform;
use serde_json::{json, Value};
use std::process::Command;
use std::time::Duration;
use sysinfo::System;

pub fn list_windows_nics() -> Vec<NetworkInterfaceInfo> {
    let mut nics = Vec::new();
    #[cfg(target_os = "windows")]
    {
        let mut cmd = Command::new("ipconfig");
        platform::apply_no_window(&mut cmd);
        let out = cmd.output();
        if let Ok(o) = out {
            let text = String::from_utf8_lossy(&o.stdout);
            let mut current_name = String::new();
            for line in text.lines() {
                let trimmed = line.trim();
                if !line.starts_with(' ') && trimmed.ends_with(':') && trimmed.len() > 2 {
                    current_name = trimmed
                        .trim_end_matches(':')
                        .replace("Ethernet adapter ", "")
                        .replace("Wireless LAN adapter ", "")
                        .replace("Unknown adapter ", "");
                } else if trimmed.contains("IPv4 Address") || trimmed.contains("IPv4") {
                    if let Some((_, rhs)) = trimmed.split_once(':') {
                        let ip = rhs.trim().trim_end_matches("(Preferred)").trim().to_string();
                        if ip.split('.').count() == 4 && !ip.starts_with("169.254.") {
                            let parts: Vec<&str> = ip.split('.').collect();
                            let cidr = format!("{}.{}.{}.0/24", parts[0], parts[1], parts[2]);
                            nics.push(NetworkInterfaceInfo {
                                name: if current_name.is_empty() {
                                    "LAN".to_string()
                                } else {
                                    current_name.clone()
                                },
                                ip,
                                cidr,
                            });
                        }
                    }
                }
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let cmd_out = Command::new("ip")
            .args(["-o", "-4", "addr", "show"])
            .output()
            .or_else(|_| Command::new("ifconfig").output());
        if let Ok(o) = cmd_out {
            let text = String::from_utf8_lossy(&o.stdout);
            for line in text.lines() {
                let t = line.trim();
                if t.contains("inet ") && !t.contains("127.0.0.1") {
                    let tokens: Vec<&str> = t.split_whitespace().collect();
                    if let Some(pos) = tokens.iter().position(|x| *x == "inet") {
                        if let Some(raw_ip) = tokens.get(pos + 1) {
                            let ip = raw_ip.split('/').next().unwrap_or("").to_string();
                            if ip.split('.').count() == 4 && !ip.starts_with("169.254.") {
                                let parts: Vec<&str> = ip.split('.').collect();
                                let cidr = format!("{}.{}.{}.0/24", parts[0], parts[1], parts[2]);
                                let name = tokens.get(1).copied().unwrap_or("eth0").to_string();
                                nics.push(NetworkInterfaceInfo { name, ip, cidr });
                            }
                        }
                    }
                }
            }
        }
    }
    nics
}

pub fn diagnose_hardware_windows() -> HardwareDiagnostics {
    let mut sys = System::new_all();
    sys.refresh_all();
    let cpu_brand = sys
        .cpus()
        .first()
        .map(|c| c.brand().trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "x86_64 Processor".to_string());
    let cpu_cores = sys.cpus().len();
    let ram_total_gb = (sys.total_memory() as f64) / 1024.0 / 1024.0 / 1024.0;
    let ram_used_gb = (sys.used_memory() as f64) / 1024.0 / 1024.0 / 1024.0;
    let os_version = System::long_os_version().unwrap_or_else(|| "Windows 10/11 x64".to_string());

    let mut gpu_cmd = if cfg!(target_os = "windows") {
        let mut c = Command::new("powershell");
        c.args([
            "-NoProfile",
            "-Command",
            "(Get-CimInstance Win32_VideoController | Select-Object -ExpandProperty Name) -join '|'",
        ]);
        c
    } else if cfg!(target_os = "macos") {
        let mut c = Command::new("system_profiler");
        c.arg("SPDisplaysDataType");
        c
    } else {
        Command::new("lspci")
    };
    platform::apply_no_window(&mut gpu_cmd);
    let gpu_out = gpu_cmd.output();

    let gpus: Vec<String> = match gpu_out {
        Ok(o) => String::from_utf8_lossy(&o.stdout)
            .trim()
            .split('|')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect(),
        Err(_) => Vec::new(),
    };

    let hw_decode = if gpus.iter().any(|g| {
        let l = g.to_lowercase();
        l.contains("nvidia") || l.contains("amd") || l.contains("radeon") || l.contains("intel")
    }) {
        "WebView2 GPU Hardware Decode (DirectML/DXVA2) · Sẵn sàng".to_string()
    } else {
        "Software / Hybrid Decode".to_string()
    };

    HardwareDiagnostics {
        cpu_brand,
        cpu_cores,
        ram_total_gb,
        ram_used_gb,
        gpus: if gpus.is_empty() {
            vec!["Microsoft Basic / Integrated GPU".to_string()]
        } else {
            gpus
        },
        os_version,
        webview_hw_decode: hw_decode,
    }
}

pub fn diagnose_vpn_windows() -> VpnDiagnostics {
    // 1. Check Tailscale CLI
    let mut ts_cmd = Command::new("tailscale");
    ts_cmd.arg("status");
    platform::apply_no_window(&mut ts_cmd);
    let ts_out = ts_cmd.output();

    let (tailscale_installed, tailscale_running, tailscale_status) = match ts_out {
        Ok(o) => {
            let stdout = String::from_utf8_lossy(&o.stdout).trim().to_string();
            let stderr = String::from_utf8_lossy(&o.stderr).trim().to_string();
            if o.status.success() && !stdout.is_empty() {
                (true, true, stdout)
            } else {
                (
                    true,
                    false,
                    if !stderr.is_empty() {
                        stderr
                    } else {
                        "Tailscale đã cài nhưng chưa kết nối.".to_string()
                    },
                )
            }
        }
        Err(_) => (
            false,
            false,
            "Chưa phát hiện Tailscale CLI trên máy.".to_string(),
        ),
    };

    // 2. Check WireGuard / Wintun tunnel via wg + ipconfig/ip
    let mut wg_cmd = Command::new("wg");
    wg_cmd.arg("show");
    platform::apply_no_window(&mut wg_cmd);
    let wg_cli = wg_cmd.output();

    let mut net_cmd = if cfg!(target_os = "windows") {
        Command::new("ipconfig")
    } else {
        let mut c = Command::new("ip");
        c.arg("link");
        c
    };
    platform::apply_no_window(&mut net_cmd);
    let ipcfg = net_cmd
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
        .unwrap_or_default();

    let mut wireguard_active = false;
    let mut wireguard_status = "Chưa phát hiện tunnel WireGuard/Wintun đang hoạt động.".to_string();
    if let Ok(o) = wg_cli {
        let s = String::from_utf8_lossy(&o.stdout).trim().to_string();
        if o.status.success() && !s.is_empty() {
            wireguard_active = true;
            wireguard_status = s;
        }
    }
    if !wireguard_active {
        let low = ipcfg.to_lowercase();
        if low.contains("wireguard") || low.contains("wintun") {
            wireguard_active = true;
            wireguard_status = "Phát hiện card mạng WireGuard/Wintun đang hoạt động.".to_string();
        }
    }

    // 3. Extract compact IPv4 route table
    let mut route_cmd = if cfg!(target_os = "windows") {
        let mut c = Command::new("route");
        c.args(["print", "-4"]);
        c
    } else if cfg!(target_os = "macos") {
        let mut c = Command::new("netstat");
        c.args(["-rn", "-f", "inet"]);
        c
    } else {
        let mut c = Command::new("ip");
        c.args(["-4", "route"]);
        c
    };
    platform::apply_no_window(&mut route_cmd);
    let route_raw = route_cmd
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
        .unwrap_or_default();

    let mut active_lines = Vec::new();
    let mut in_routes = false;
    for line in route_raw.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("0.0.0.0") || (in_routes && trimmed.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false)) {
            in_routes = true;
            // collapse multiple spaces
            let compact = trimmed.split_whitespace().collect::<Vec<_>>().join(" ");
            active_lines.push(compact);
            if active_lines.len() >= 10 {
                break;
            }
        } else if in_routes && trimmed.starts_with("===") {
            break;
        }
    }
    let route_table_v4 = if active_lines.is_empty() {
        "Không đọc được bảng định tuyến IPv4.".to_string()
    } else {
        active_lines.join(" ")
    };

    VpnDiagnostics {
        tailscale_installed,
        tailscale_running,
        tailscale_status,
        wireguard_active,
        wireguard_status,
        route_table_v4,
    }
}

pub fn open_windows_vpn_settings() -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        let mut cmd = Command::new("cmd");
        cmd.args(["/C", "start", "", "ms-settings:network-vpn"]);
        platform::apply_no_window(&mut cmd);
        cmd.spawn()
            .map_err(|e| format!("Không thể mở Cài đặt VPN Windows: {e}"))?;
        return Ok(());
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg("x-apple.systempreferences:com.apple.Network-Settings.extension")
            .spawn()
            .map_err(|e| format!("Không thể mở Cài đặt mạng macOS: {e}"))?;
        return Ok(());
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        Command::new("nm-connection-editor")
            .spawn()
            .map_err(|e| format!("Không thể mở cài đặt VPN Linux: {e}"))?;
        Ok(())
    }
}

pub fn apply_windows_autostart(enabled: bool) -> Result<(), String> {
    platform::apply_os_autostart(enabled)
}

/// Real IMOU OpenAPI accessToken authentication (MD5 sign: time:...,nonce:...,appSecret:...)
pub async fn imou_openapi_token_with_ttl(
    server_host: &str,
    app_id: &str,
    app_secret: &str,
) -> Result<(String, i64), String> {
    if app_id.trim().is_empty() || app_secret.trim().is_empty() {
        return Err("Vui lòng nhập đầy đủ AppId và AppSecret từ open.imoulife.com".to_string());
    }
    let ts = chrono::Utc::now().timestamp();
    let nonce = uuid::Uuid::new_v4().to_string().replace('-', "");
    let sign_src = format!("time:{ts},nonce:{nonce},appSecret:{}", app_secret.trim());
    let sign = md5_hex(sign_src.as_bytes());
    let req_id = uuid::Uuid::new_v4().to_string();

    let url = format!("https://{}/openapi/accessToken", server_host.trim());
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| e.to_string())?;

    let resp = client
        .post(&url)
        .json(&json!({
            "system": {
                "ver": "1.0",
                "appId": app_id.trim(),
                "sign": sign,
                "time": ts,
                "nonce": nonce
            },
            "id": req_id,
            "params": {}
        }))
        .send()
        .await
        .map_err(|e| format!("Lỗi kết nối IMOU OpenAPI ({server_host}): {e}"))?;

    let data: Value = resp.json().await.map_err(|e| e.to_string())?;
    let code = data["result"]["code"].as_str().unwrap_or("");
    if code == "0" {
        if let Some(tok) = data["result"]["data"]["accessToken"].as_str() {
            let ttl = data["result"]["data"]["expireTime"]
                .as_i64()
                .unwrap_or(259200)
                .max(300);
            return Ok((tok.to_string(), ttl));
        }
    }
    let msg = data["result"]["msg"]
        .as_str()
        .unwrap_or("IMOU OpenAPI từ chối xác thực (kiểm tra lại AppId / AppSecret / Vùng máy chủ)");
    Err(format!("IMOU OpenAPI [{code}]: {msg}"))
}

pub async fn imou_openapi_list_devices(
    server_host: &str,
    app_id: &str,
    app_secret: &str,
    access_token: &str,
) -> Result<Vec<CloudDeviceItem>, String> {
    let ts = chrono::Utc::now().timestamp();
    let nonce = uuid::Uuid::new_v4().to_string().replace('-', "");
    let sign_src = format!("time:{ts},nonce:{nonce},appSecret:{}", app_secret.trim());
    let sign = md5_hex(sign_src.as_bytes());
    let req_id = uuid::Uuid::new_v4().to_string();

    let url = format!("https://{}/openapi/deviceBaseList", server_host.trim());
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(12))
        .build()
        .map_err(|e| e.to_string())?;

    let resp = client
        .post(&url)
        .json(&json!({
            "system": {
                "ver": "1.0",
                "appId": app_id.trim(),
                "sign": sign,
                "time": ts,
                "nonce": nonce
            },
            "id": req_id,
            "params": {
                "token": access_token,
                "bindId": -1,
                "limit": 50,
                "type": "bind"
            }
        }))
        .send()
        .await
        .map_err(|e| format!("Lỗi tải danh sách thiết bị IMOU: {e}"))?;

    let data: Value = resp.json().await.map_err(|e| e.to_string())?;
    let code = data["result"]["code"].as_str().unwrap_or("");
    if code != "0" {
        let msg = data["result"]["msg"].as_str().unwrap_or("Lỗi đồng bộ thiết bị IMOU");
        return Err(format!("IMOU [{code}]: {msg}"));
    }

    let mut out = Vec::new();
    if let Some(arr) = data["result"]["data"]["deviceList"].as_array() {
        for d in arr {
            let status_val = d["status"].as_str().unwrap_or("");
            let is_on = status_val == "online" || d["status"].as_i64() == Some(1);
            out.push(CloudDeviceItem {
                device_id: d["deviceId"].as_str().unwrap_or("").to_string(),
                name: d["name"].as_str().unwrap_or("IMOU Camera").to_string(),
                model: d["deviceModel"].as_str().unwrap_or("IMOU").to_string(),
                status: if is_on { "online" } else { "offline" }.to_string(),
                channel_count: d["channels"].as_array().map(|a| a.len() as u16).unwrap_or(1).max(1),
            });
        }
    }
    Ok(out)
}

async fn imou_openapi_call(
    server_host: &str,
    app_id: &str,
    app_secret: &str,
    endpoint: &str,
    params: Value,
) -> Result<Value, String> {
    let ts = chrono::Utc::now().timestamp();
    let nonce = uuid::Uuid::new_v4().to_string().replace('-', "");
    let sign_src = format!("time:{ts},nonce:{nonce},appSecret:{}", app_secret.trim());
    let sign = md5_hex(sign_src.as_bytes());
    let req_id = uuid::Uuid::new_v4().to_string();

    let url = format!("https://{}/openapi/{endpoint}", server_host.trim());
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| e.to_string())?;

    let resp = client
        .post(&url)
        .json(&json!({
            "system": {
                "ver": "1.0",
                "appId": app_id.trim(),
                "sign": sign,
                "time": ts,
                "nonce": nonce
            },
            "id": req_id,
            "params": params
        }))
        .send()
        .await
        .map_err(|e| format!("Lỗi kết nối IMOU/Dahua OpenAPI ({endpoint}): {e}"))?;

    let data: Value = resp.json().await.map_err(|e| e.to_string())?;
    let code = data["result"]["code"].as_str().unwrap_or("");
    if code == "0" {
        Ok(data["result"]["data"].clone())
    } else {
        let msg = data["result"]["msg"]
            .as_str()
            .unwrap_or("IMOU OpenAPI từ chối yêu cầu");
        Err(format!("IMOU [{code}]: {msg}"))
    }
}

/// Binds a physical IMOU / Dahua camera (by Serial + Safety Code) to the Open Platform account.
pub async fn imou_openapi_bind_device(
    server_host: &str,
    app_id: &str,
    app_secret: &str,
    access_token: &str,
    device_id: &str,
    safety_code: &str,
) -> Result<String, String> {
    let dev = device_id.trim();
    if dev.is_empty() {
        return Err("Chưa nhập Serial Number (Device ID) của camera".to_string());
    }
    let _ = imou_openapi_call(
        server_host,
        app_id,
        app_secret,
        "bindDevice",
        json!({
            "token": access_token.trim(),
            "deviceId": dev,
            "code": safety_code.trim()
        }),
    )
    .await?;
    Ok(format!("Đã gắn thành công thiết bị {dev} vào tài khoản IMOU Cloud!"))
}

/// Provisions Cloud Live Streaming (`bindDeviceLive`) and retrieves HTTPS HLS (`.m3u8`) HD & SD URLs.
pub async fn imou_openapi_get_live_urls(
    server_host: &str,
    app_id: &str,
    app_secret: &str,
    access_token: &str,
    device_id: &str,
    channel_id: &str,
) -> Result<(String, String), String> {
    let ch = if channel_id.trim().is_empty() { "0" } else { channel_id.trim() };

    // Try creating HD (streamId=0) & SD (streamId=1) live routes (ignore "already created" errors)
    for sid in [0, 1] {
        let _ = imou_openapi_call(
            server_host,
            app_id,
            app_secret,
            "bindDeviceLive",
            json!({
                "token": access_token.trim(),
                "deviceId": device_id.trim(),
                "channelId": ch,
                "streamId": sid,
                "liveMode": "proxy"
            }),
        )
        .await;
    }

    let info = imou_openapi_call(
        server_host,
        app_id,
        app_secret,
        "getLiveStreamInfo",
        json!({
            "token": access_token.trim(),
            "deviceId": device_id.trim(),
            "channelId": ch
        }),
    )
    .await?;

    let mut hd_url = String::new();
    let mut sd_url = String::new();
    if let Some(streams) = info["streams"].as_array() {
        for s in streams {
            let hls = s["hls"].as_str().unwrap_or("").trim();
            if hls.is_empty() {
                continue;
            }
            let sid = s["streamId"].as_i64().unwrap_or(0);
            let is_https = hls.starts_with("https://");
            if sid == 0 && (hd_url.is_empty() || is_https) {
                hd_url = hls.to_string();
            } else if sid == 1 && (sd_url.is_empty() || is_https) {
                sd_url = hls.to_string();
            } else if hd_url.is_empty() {
                hd_url = hls.to_string();
            }
        }
    }
    if hd_url.is_empty() && !sd_url.is_empty() {
        hd_url = sd_url.clone();
    }
    if sd_url.is_empty() && !hd_url.is_empty() {
        sd_url = hd_url.clone();
    }
    if hd_url.is_empty() {
        return Err(
            "Không nhận được link luồng Live (HLS) từ IMOU Cloud. Hãy kiểm tra đã kích hoạt Cloud Live Streaming trên open.imoulife.com chưa."
                .to_string(),
        );
    }
    Ok((hd_url, sd_url))
}

// =========================================================================
// EZVIZ OpenAPI (open.ys7.com / isgpopen.ezvizlife.com / ieuopen / iusopen)
// =========================================================================

pub async fn ezviz_openapi_token(
    server_host: &str,
    app_key: &str,
    app_secret: &str,
) -> Result<(String, String, i64), String> {
    if app_key.trim().is_empty() || app_secret.trim().is_empty() {
        return Err("Vui lòng nhập đầy đủ AppKey và AppSecret của EZVIZ Open Platform".to_string());
    }
    let host = server_host.trim().trim_start_matches("https://").trim_end_matches('/');
    let url = format!("https://{host}/api/lapp/token/get");
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(12))
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client
        .post(&url)
        .form(&[("appKey", app_key.trim()), ("appSecret", app_secret.trim())])
        .send()
        .await
        .map_err(|e| format!("Lỗi kết nối EZVIZ OpenAPI ({host}): {e}"))?;
    let data: Value = resp.json().await.map_err(|e| e.to_string())?;
    let code = data["code"].as_str().unwrap_or("");
    if code == "200" {
        let tok = data["data"]["accessToken"]
            .as_str()
            .ok_or_else(|| "EZVIZ không trả về accessToken".to_string())?
            .to_string();
        let area = data["data"]["areaDomain"]
            .as_str()
            .map(|s| s.trim_start_matches("https://").trim_end_matches('/').to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| host.to_string());
        let now_sec = chrono::Utc::now().timestamp();
        let ttl = data["data"]["expireTime"]
            .as_i64()
            .map(|ms| (ms / 1000 - now_sec).max(3600))
            .unwrap_or(6 * 86400);
        Ok((tok, area, ttl))
    } else {
        let msg = data["msg"].as_str().unwrap_or("EZVIZ từ chối xác thực");
        Err(format!("EZVIZ [{code}]: {msg}"))
    }
}

pub async fn ezviz_openapi_bind_device(
    server_host: &str,
    access_token: &str,
    device_serial: &str,
    validate_code: &str,
) -> Result<String, String> {
    let host = server_host.trim().trim_start_matches("https://").trim_end_matches('/');
    let url = format!("https://{host}/api/lapp/device/add");
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(12))
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client
        .post(&url)
        .form(&[
            ("accessToken", access_token.trim()),
            ("deviceSerial", device_serial.trim()),
            ("validateCode", validate_code.trim()),
        ])
        .send()
        .await
        .map_err(|e| format!("Lỗi gắn thiết bị EZVIZ: {e}"))?;
    let data: Value = resp.json().await.map_err(|e| e.to_string())?;
    let code = data["code"].as_str().unwrap_or("");
    if code == "200" {
        Ok(format!("Đã gắn thành công thiết bị EZVIZ {}", device_serial.trim()))
    } else {
        let msg = data["msg"].as_str().unwrap_or("Không thể gắn thiết bị EZVIZ");
        Err(format!("EZVIZ [{code}]: {msg}"))
    }
}

pub async fn ezviz_openapi_list_devices(
    server_host: &str,
    access_token: &str,
) -> Result<Vec<CloudDeviceItem>, String> {
    let host = server_host.trim().trim_start_matches("https://").trim_end_matches('/');
    let url = format!("https://{host}/api/lapp/device/list");
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(12))
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client
        .post(&url)
        .form(&[
            ("accessToken", access_token.trim()),
            ("pageStart", "0"),
            ("pageSize", "50"),
        ])
        .send()
        .await
        .map_err(|e| format!("Lỗi tải danh sách thiết bị EZVIZ: {e}"))?;
    let data: Value = resp.json().await.map_err(|e| e.to_string())?;
    let code = data["code"].as_str().unwrap_or("");
    if code != "200" {
        let msg = data["msg"].as_str().unwrap_or("Lỗi đồng bộ EZVIZ");
        return Err(format!("EZVIZ [{code}]: {msg}"));
    }
    let mut out = Vec::new();
    if let Some(arr) = data["data"].as_array() {
        for d in arr {
            let online = d["status"].as_i64() == Some(1);
            out.push(CloudDeviceItem {
                device_id: d["deviceSerial"].as_str().unwrap_or("").to_string(),
                name: d["deviceName"].as_str().unwrap_or("EZVIZ Camera").to_string(),
                model: d["deviceType"].as_str().unwrap_or("EZVIZ").to_string(),
                status: if online { "online" } else { "offline" }.to_string(),
                channel_count: 1,
            });
        }
    }
    Ok(out)
}

pub async fn ezviz_openapi_get_live_url(
    server_host: &str,
    access_token: &str,
    device_serial: &str,
    channel_no: u16,
    verify_code: &str,
) -> Result<(String, String), String> {
    let host = server_host.trim().trim_start_matches("https://").trim_end_matches('/');
    let url = format!("https://{host}/api/lapp/v2/live/address/get");
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(12))
        .build()
        .map_err(|e| e.to_string())?;

    let fetch_q = |quality: &str| {
        let client = client.clone();
        let url = url.clone();
        let tok = access_token.trim().to_string();
        let dev = device_serial.trim().to_string();
        let ch = channel_no.max(1).to_string();
        let code = verify_code.trim().to_string();
        let q = quality.to_string();
        async move {
            let mut form = vec![
                ("accessToken", tok),
                ("deviceSerial", dev),
                ("channelNo", ch),
                ("protocol", "2".to_string()), // HLS .m3u8
                ("quality", q),
            ];
            if !code.is_empty() {
                form.push(("code", code));
            }
            let r = client.post(&url).form(&form).send().await.map_err(|e| e.to_string())?;
            let data: Value = r.json().await.map_err(|e| e.to_string())?;
            if data["code"].as_str() == Some("200") {
                if let Some(u) = data["data"]["url"].as_str() {
                    return Ok(u.to_string());
                }
            }
            Err(format!(
                "EZVIZ [{}]: {}",
                data["code"].as_str().unwrap_or("ERR"),
                data["msg"].as_str().unwrap_or("Không lấy được luồng Live HLS")
            ))
        }
    };

    let hd = fetch_q("1").await;
    let sd = fetch_q("2").await;
    match (hd, sd) {
        (Ok(h), Ok(s)) => Ok((h, s)),
        (Ok(h), Err(_)) => Ok((h.clone(), h)),
        (Err(_), Ok(s)) => Ok((s.clone(), s)),
        (Err(e), Err(_)) => Err(e),
    }
}

// =========================================================================
// Hik-Connect / HikCentral Connect OpenAPI (isgp/ieu/ius.hikcentralconnect.com)
// =========================================================================

pub async fn hik_openapi_token(
    server_host: &str,
    app_key: &str,
    secret_key: &str,
) -> Result<(String, String, i64), String> {
    if app_key.trim().is_empty() || secret_key.trim().is_empty() {
        return Err("Vui lòng nhập đầy đủ AppKey và SecretKey của HikCentral / Hik-Connect OpenAPI".to_string());
    }
    let host = server_host.trim().trim_start_matches("https://").trim_end_matches('/');
    let url = format!("https://{host}/api/hccgw/platform/v1/token/get");
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(12))
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client
        .post(&url)
        .json(&json!({
            "appKey": app_key.trim(),
            "secretKey": secret_key.trim()
        }))
        .send()
        .await
        .map_err(|e| format!("Lỗi kết nối Hik-Connect OpenAPI ({host}): {e}"))?;
    let data: Value = resp.json().await.map_err(|e| e.to_string())?;
    let err_code = data["errorCode"].as_str().unwrap_or("");
    if err_code == "0" || data["data"]["accessToken"].as_str().is_some() {
        let tok = data["data"]["accessToken"]
            .as_str()
            .ok_or_else(|| "Hik-Connect không trả về accessToken".to_string())?
            .to_string();
        let area = data["data"]["areaDomain"]
            .as_str()
            .map(|s| s.trim_start_matches("https://").trim_end_matches('/').to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| host.to_string());
        let now_sec = chrono::Utc::now().timestamp();
        let ttl = data["data"]["expireTime"]
            .as_i64()
            .map(|v| {
                if v > 1_000_000_000_000 {
                    (v / 1000 - now_sec).max(3600)
                } else if v > 1_000_000_000 {
                    (v - now_sec).max(3600)
                } else {
                    v.max(3600)
                }
            })
            .unwrap_or(6 * 86400);
        Ok((tok, area, ttl))
    } else {
        let msg = data["message"]
            .as_str()
            .unwrap_or("Hik-Connect OpenAPI từ chối xác thực");
        Err(format!("Hik-Connect [{err_code}]: {msg}"))
    }
}

pub async fn hik_openapi_list_devices(
    server_host: &str,
    access_token: &str,
) -> Result<Vec<CloudDeviceItem>, String> {
    let host = server_host.trim().trim_start_matches("https://").trim_end_matches('/');
    let url = format!("https://{host}/api/hccgw/resource/v1/devices/get");
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(12))
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client
        .post(&url)
        .header("Token", access_token.trim())
        .json(&json!({ "pageIndex": 1, "pageSize": 50 }))
        .send()
        .await
        .map_err(|e| format!("Lỗi tải danh sách thiết bị Hik-Connect: {e}"))?;
    let data: Value = resp.json().await.map_err(|e| e.to_string())?;
    let err_code = data["errorCode"].as_str().unwrap_or("");
    if !err_code.is_empty() && err_code != "0" {
        let msg = data["message"].as_str().unwrap_or("Lỗi đồng bộ Hik-Connect");
        return Err(format!("Hik-Connect [{err_code}]: {msg}"));
    }
    let mut out = Vec::new();
    let list_opt = data["data"]["device"].as_array().or_else(|| data["data"]["list"].as_array());
    if let Some(arr) = list_opt {
        for d in arr {
            let online = d["onlineStatus"].as_i64() == Some(1) || d["status"].as_i64() == Some(1);
            out.push(CloudDeviceItem {
                device_id: d["deviceSerial"]
                    .as_str()
                    .or_else(|| d["id"].as_str())
                    .unwrap_or("")
                    .to_string(),
                name: d["name"]
                    .as_str()
                    .or_else(|| d["deviceName"].as_str())
                    .unwrap_or("Hikvision Camera")
                    .to_string(),
                model: d["type"]
                    .as_str()
                    .or_else(|| d["deviceModel"].as_str())
                    .unwrap_or("Hikvision")
                    .to_string(),
                status: if online { "online" } else { "offline" }.to_string(),
                channel_count: 1,
            });
        }
    }
    Ok(out)
}

pub async fn hik_openapi_get_live_url(
    server_host: &str,
    access_token: &str,
    device_id: &str,
) -> Result<(String, String), String> {
    let host = server_host.trim().trim_start_matches("https://").trim_end_matches('/');
    let url = format!("https://{host}/api/hccgw/video/v1/live/address/get");
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(12))
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client
        .post(&url)
        .header("Token", access_token.trim())
        .json(&json!({
            "resourceId": device_id.trim(),
            "protocol": 2,
            "quality": 1
        }))
        .send()
        .await
        .map_err(|e| format!("Lỗi lấy link Live Hik-Connect: {e}"))?;
    let data: Value = resp.json().await.map_err(|e| e.to_string())?;
    if let Some(u) = data["data"]["url"].as_str() {
        return Ok((u.to_string(), u.to_string()));
    }
    let msg = data["message"]
        .as_str()
        .unwrap_or("Không lấy được luồng Live HLS từ Hik-Connect OpenAPI");
    Err(format!("Hik-Connect: {msg}"))
}

/// Pure-Rust RFC 1321 MD5 for IMOU OpenAPI request signing
fn md5_hex(input: &[u8]) -> String {
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22,
        5,  9, 14, 20, 5,  9, 14, 20, 5,  9, 14, 20, 5,  9, 14, 20,
        4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23,
        6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    const K: [u32; 64] = [
        0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613, 0xfd469501,
        0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be, 0x6b901122, 0xfd987193, 0xa679438e, 0x49b40821,
        0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa, 0xd62f105d, 0x02441453, 0xd8a1e681, 0xe7d3fbc8,
        0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed, 0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a,
        0xfffa3942, 0x8771f681, 0x6d9d6122, 0xfde5380c, 0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70,
        0x289b7ec6, 0xeaa127fa, 0xd4ef3085, 0x04881d05, 0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665,
        0xf4292244, 0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1,
        0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1, 0xf7537e82, 0xbd3af235, 0x2ad7d2bb, 0xeb86d391,
    ];

    let mut a0: u32 = 0x67452301;
    let mut b0: u32 = 0xefcdab89;
    let mut c0: u32 = 0x98badcfe;
    let mut d0: u32 = 0x10325476;

    let bit_len = (input.len() as u64).wrapping_mul(8);
    let mut msg = input.to_vec();
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_le_bytes());

    for chunk in msg.chunks_exact(64) {
        let mut m = [0u32; 16];
        for i in 0..16 {
            m[i] = u32::from_le_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
        for i in 0..64 {
            let (f, g) = match i {
                0..=15 => ((b & c) | ((!b) & d), i),
                16..=31 => ((d & b) | ((!d) & c), (5 * i + 1) % 16),
                32..=47 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | (!d)), (7 * i) % 16),
            };
            let f = f.wrapping_add(a).wrapping_add(K[i]).wrapping_add(m[g]);
            a = d;
            d = c;
            c = b;
            b = b.wrapping_add(f.rotate_left(S[i]));
        }
        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }

    let mut out = [0u8; 16];
    out[0..4].copy_from_slice(&a0.to_le_bytes());
    out[4..8].copy_from_slice(&b0.to_le_bytes());
    out[8..12].copy_from_slice(&c0.to_le_bytes());
    out[12..16].copy_from_slice(&d0.to_le_bytes());
    hex::encode(out)
}

pub async fn verify_telegram_bot(token: &str) -> Result<Value, String> {
    let token = token.trim();
    if token.is_empty() {
        return Err("Chưa nhập Bot Token".to_string());
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(8))
        .build()
        .map_err(|e| e.to_string())?;
    let url = format!("https://api.telegram.org/bot{token}/getMe");
    let resp = client
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("Lỗi kết nối Telegram API: {e}"))?;
    let data: Value = resp.json().await.map_err(|e| e.to_string())?;
    if data["ok"].as_bool() == Some(true) {
        Ok(data["result"].clone())
    } else {
        Err(data["description"]
            .as_str()
            .unwrap_or("Bot Token không hợp lệ")
            .to_string())
    }
}

pub async fn poll_telegram_pair(token: &str, code: &str) -> Result<Option<String>, String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(8))
        .build()
        .map_err(|e| e.to_string())?;
    let url = format!("https://api.telegram.org/bot{}/getUpdates", token.trim());
    let resp = client
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("Lỗi getUpdates: {e}"))?;
    let data: Value = resp.json().await.map_err(|e| e.to_string())?;
    if let Some(arr) = data["result"].as_array() {
        for item in arr.iter().rev() {
            if let Some(text) = item["message"]["text"].as_str() {
                if text.contains(code) || text.trim() == "/id" {
                    if let Some(chat_id) = item["message"]["chat"]["id"].as_i64() {
                        return Ok(Some(chat_id.to_string()));
                    }
                }
            }
        }
    }
    Ok(None)
}

pub async fn send_telegram_message(token: &str, chat_id: &str, text: &str) -> Result<String, String> {
    if token.trim().is_empty() || chat_id.trim().is_empty() {
        return Err("Thiếu Bot Token hoặc Chat ID".to_string());
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| e.to_string())?;
    let url = format!("https://api.telegram.org/bot{}/sendMessage", token.trim());
    let resp = client
        .post(&url)
        .json(&json!({
            "chat_id": chat_id.trim(),
            "text": text,
            "parse_mode": "HTML"
        }))
        .send()
        .await
        .map_err(|e| format!("Gửi Telegram lỗi: {e}"))?;
    let data: Value = resp.json().await.map_err(|e| e.to_string())?;
    if data["ok"].as_bool() == Some(true) {
        Ok("Đã gửi tin nhắn Telegram thành công".to_string())
    } else {
        Err(data["description"]
            .as_str()
            .unwrap_or("Telegram từ chối tin nhắn")
            .to_string())
    }
}

pub async fn verify_gemini_api_key(api_key: &str) -> Result<String, String> {
    let key = api_key.trim();
    if key.is_empty() {
        return Err("Chưa nhập Gemini API Key".to_string());
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| e.to_string())?;
    let url = format!("https://generativelanguage.googleapis.com/v1beta/models?key={key}");
    let resp = client
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("Không kết nối được Gemini API: {e}"))?;
    if resp.status().is_success() {
        Ok("Gemini API Key hợp lệ · Sẵn sàng phân tích 2 tầng (Flash-Lite → Flash)".to_string())
    } else {
        let txt = resp.text().await.unwrap_or_default();
        Err(format!(
            "Gemini API Key không hợp lệ: {}",
            txt.chars().take(180).collect::<String>()
        ))
    }
}

pub async fn analyze_frame_with_gemini(
    api_key: &str,
    image_data_url: Option<&str>,
    prompt_context: &str,
) -> Result<String, String> {
    let key = api_key.trim();
    if key.is_empty() {
        return Err("Chưa cấu hình Gemini API Key".to_string());
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| e.to_string())?;

    let mut parts = vec![json!({
        "text": format!(
            "Bạn là chuyên gia phân tích an ninh CCTV. Hãy mô tả ngắn gọn bằng tiếng Việt (tối đa 3 câu) những gì xuất hiện trong khung hình camera sau (người, phương tiện, hành vi bất thường, té ngã hoặc khói lửa): {prompt_context}"
        )
    })];

    if let Some(data_url) = image_data_url {
        if let Some((_, b64)) = data_url.split_once("base64,") {
            parts.push(json!({
                "inline_data": {
                    "mime_type": "image/jpeg",
                    "data": b64
                }
            }));
        }
    }

    let url = format!(
        "https://generativelanguage.googleapis.com/v1beta/models/gemini-2.5-flash-lite:generateContent?key={key}"
    );
    let resp = client
        .post(&url)
        .json(&json!({ "contents": [{ "parts": parts }] }))
        .send()
        .await
        .map_err(|e| format!("Lỗi gọi Gemini: {e}"))?;

    let data: Value = resp.json().await.map_err(|e| e.to_string())?;
    if let Some(txt) = data["candidates"][0]["content"]["parts"][0]["text"].as_str() {
        Ok(txt.trim().to_string())
    } else {
        Err(format!(
            "Gemini không trả về kết quả: {}",
            data.to_string().chars().take(200).collect::<String>()
        ))
    }
}
