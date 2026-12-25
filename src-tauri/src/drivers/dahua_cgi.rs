//! Clean-room Dahua / KBVision / IMOU LAN HTTP CGI driver (Digest Auth).
//! Implements documented HTTP CGI commands without requiring ONVIF or proprietary NetSDK binaries.

use crate::drivers::digest::{build_http_client, send_with_auth};
use crate::models::{Camera, PtzCommand};
use reqwest::Method;

#[derive(Debug, Clone)]
pub struct DahuaDeviceInfo {
    pub device_type: String,
    #[allow(dead_code)]
    pub serial: String,
}

fn parse_kv_line(text: &str, key: &str) -> String {
    for line in text.lines() {
        if let Some((k, v)) = line.split_once('=') {
            if k.trim().eq_ignore_ascii_case(key) {
                return v.trim().to_string();
            }
        }
    }
    String::new()
}

/// Probes whether the camera speaks Dahua / KBVision / IMOU HTTP CGI.
pub async fn probe_dahua_cgi(
    ip: &str,
    http_port: u16,
    username: &str,
    password: &str,
) -> Option<DahuaDeviceInfo> {
    let client = build_http_client(900).ok()?;
    let port = if http_port == 0 { 80 } else { http_port };
    let url = format!("http://{ip}:{port}/cgi-bin/magicBox.cgi?action=getSystemInfo");
    let resp = send_with_auth(&client, Method::GET, &url, username, password, None, None)
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let body = resp.text().await.ok()?;
    if !body.contains("deviceType") && !body.contains("serialNumber") && !body.contains("processor") {
        return None;
    }
    Some(DahuaDeviceInfo {
        device_type: parse_kv_line(&body, "deviceType"),
        serial: parse_kv_line(&body, "serialNumber"),
    })
}

fn parse_preset_num(preset: &Option<String>) -> u16 {
    preset
        .as_deref()
        .map(|s| {
            let digits: String = s.chars().filter(|c| c.is_ascii_digit()).collect();
            digits.parse::<u16>().unwrap_or(1)
        })
        .unwrap_or(1)
        .max(1)
}

fn direction_from_move(pan: f32, tilt: f32, zoom: f32) -> &'static str {
    if zoom > 0.05 {
        return "zoom_in";
    }
    if zoom < -0.05 {
        return "zoom_out";
    }
    match (pan > 0.1, pan < -0.1, tilt > 0.1, tilt < -0.1) {
        (true, _, true, _) => "up_right",
        (true, _, _, true) => "down_right",
        (_, true, true, _) => "up_left",
        (_, true, _, true) => "down_left",
        (true, _, _, _) => "right",
        (_, true, _, _) => "left",
        (_, _, true, _) => "up",
        (_, _, _, true) => "down",
        _ => "stop",
    }
}

/// Sends PTZ move/stop/preset/home over Dahua HTTP CGI (`/cgi-bin/ptz.cgi`).
pub async fn ptz_control(cam: &Camera, cmd: &PtzCommand) -> Result<String, String> {
    let client = build_http_client(900)?;
    let port = if cam.onvif_port == 0 { 80 } else { cam.onvif_port };
    let ch = cam.channel.max(1);
    let speed = ((cmd.speed.clamp(0.1, 1.0)) * 8.0).round().clamp(1.0, 8.0) as u8;
    let effective_action = if cmd.action == "move" {
        direction_from_move(cmd.pan, cmd.tilt, cmd.zoom)
    } else {
        cmd.action.as_str()
    };

    let url = match effective_action {
        "goto_preset" => {
            let preset = parse_preset_num(&cmd.preset);
            format!(
                "http://{}:{}/cgi-bin/ptz.cgi?action=start&channel={}&code=GotoPreset&arg1=0&arg2={}&arg3=0",
                cam.ip, port, ch, preset
            )
        }
        "set_preset" => {
            let preset = parse_preset_num(&cmd.preset);
            format!(
                "http://{}:{}/cgi-bin/ptz.cgi?action=start&channel={}&code=SetPreset&arg1=0&arg2={}&arg3=0",
                cam.ip, port, ch, preset
            )
        }
        "home" => format!(
            "http://{}:{}/cgi-bin/ptz.cgi?action=start&channel={}&code=GotoPreset&arg1=0&arg2=1&arg3=0",
            cam.ip, port, ch
        ),
        "stop" => {
            // Stop active pan/tilt/zoom codes cleanly; fail fast if CGI endpoint is unreachable (e.g. IMOU Wi-Fi)
            let mut any_ok = false;
            for code in ["Up", "Left", "ZoomTele"] {
                let stop_url = format!(
                    "http://{}:{}/cgi-bin/ptz.cgi?action=stop&channel={}&code={}&arg1=0&arg2=1&arg3=0",
                    cam.ip, port, ch, code
                );
                match send_with_auth(
                    &client,
                    Method::GET,
                    &stop_url,
                    &cam.username,
                    &cam.password,
                    None,
                    None,
                )
                .await
                {
                    Ok(r) if r.status().is_success() => {
                        any_ok = true;
                    }
                    Err(e) if !any_ok => {
                        return Err(format!("Dahua CGI Stop không phản hồi: {e}"));
                    }
                    _ => {}
                }
            }
            if any_ok {
                return Ok("Dahua CGI: Đã dừng PTZ".to_string());
            }
            return Err("Dahua CGI Stop bị từ chối".to_string());
        }
        other => {
            let (code, arg1, arg2) = match other {
                "up" => ("Up", 0, speed),
                "down" => ("Down", 0, speed),
                "left" => ("Left", 0, speed),
                "right" => ("Right", 0, speed),
                "up_left" => ("LeftUp", speed, speed),
                "up_right" => ("RightUp", speed, speed),
                "down_left" => ("LeftDown", speed, speed),
                "down_right" => ("RightDown", speed, speed),
                "zoom_in" => ("ZoomTele", 0, speed),
                "zoom_out" => ("ZoomWide", 0, speed),
                _ => return Err(format!("Lệnh PTZ không hỗ trợ: {other}")),
            };
            format!(
                "http://{}:{}/cgi-bin/ptz.cgi?action=start&channel={}&code={}&arg1={}&arg2={}&arg3=0",
                cam.ip, port, ch, code, arg1, arg2
            )
        }
    };

    let resp = send_with_auth(
        &client,
        Method::GET,
        &url,
        &cam.username,
        &cam.password,
        None,
        None,
    )
    .await?;
    if resp.status().is_success() {
        let body = resp.text().await.unwrap_or_default();
        if body.to_lowercase().contains("error") {
            return Err(format!("Dahua CGI từ chối: {}", body.trim()));
        }
        Ok(format!("Dahua CGI PTZ: {}", cmd.action))
    } else {
        Err(format!("Dahua CGI HTTP {}", resp.status().as_u16()))
    }
}

/// Lists NVR channel names via Dahua HTTP CGI (`configManager.cgi?action=getConfig&name=ChannelTitle`).
pub async fn list_nvr_channels(
    host: &str,
    http_port: u16,
    username: &str,
    password: &str,
) -> Vec<(u16, String)> {
    let Ok(client) = build_http_client(2200) else {
        return Vec::new();
    };
    let port = if http_port == 0 { 80 } else { http_port };
    let url = format!("http://{host}:{port}/cgi-bin/configManager.cgi?action=getConfig&name=ChannelTitle");
    let Ok(resp) = send_with_auth(&client, Method::GET, &url, username, password, None, None).await else {
        return Vec::new();
    };
    if !resp.status().is_success() {
        return Vec::new();
    }
    let Ok(body) = resp.text().await else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for line in body.lines() {
        // table.ChannelTitle[0].Name=Cong Truoc
        if let Some(rest) = line.strip_prefix("table.ChannelTitle[") {
            if let Some((idx_s, tail)) = rest.split_once("].Name=") {
                if let Ok(idx0) = idx_s.parse::<u16>() {
                    let ch = idx0 + 1;
                    let title = tail.trim();
                    out.push((
                        ch,
                        if title.is_empty() {
                            format!("CH{ch:02}")
                        } else {
                            title.to_string()
                        },
                    ));
                }
            }
        }
    }
    out
}

/// Captures a live JPEG snapshot directly via Dahua HTTP CGI (`/cgi-bin/snapshot.cgi`).
pub async fn capture_snapshot(cam: &Camera) -> Result<Vec<u8>, String> {
    let client = build_http_client(1200)?;
    let port = if cam.onvif_port == 0 { 80 } else { cam.onvif_port };
    let ch = cam.channel.max(1);
    let url = format!("http://{}:{}/cgi-bin/snapshot.cgi?channel={}", cam.ip, port, ch);
    let resp = send_with_auth(
        &client,
        Method::GET,
        &url,
        &cam.username,
        &cam.password,
        None,
        None,
    )
    .await?;
    if !resp.status().is_success() {
        return Err(format!("Dahua Snapshot HTTP {}", resp.status().as_u16()));
    }
    let bytes = resp.bytes().await.map_err(|e| e.to_string())?;
    if bytes.len() < 128 || bytes[0] != 0xFF || bytes[1] != 0xD8 {
        return Err("Dahua CGI không trả về ảnh JPEG hợp lệ".to_string());
    }
    Ok(bytes.to_vec())
}

/// Reads current device clock via Dahua CGI (`global.cgi?action=getCurrentTime`).
pub async fn get_time_info(
    host: &str,
    http_port: u16,
    username: &str,
    password: &str,
) -> Result<serde_json::Value, String> {
    let client = build_http_client(3000)?;
    let port = if http_port == 0 { 80 } else { http_port };
    let url = format!("http://{host}:{port}/cgi-bin/global.cgi?action=getCurrentTime");
    let resp = send_with_auth(&client, Method::GET, &url, username, password, None, None).await?;
    if !resp.status().is_success() {
        return Err(format!("Dahua getCurrentTime HTTP {}", resp.status().as_u16()));
    }
    let body = resp.text().await.unwrap_or_default();
    Ok(serde_json::json!({
        "protocol": "dahua_cgi",
        "local_time": parse_kv_line(&body, "result"),
    }))
}

/// Enables automatic Internet NTP sync on Dahua / KBVision / IMOU devices.
pub async fn set_ntp_config(
    host: &str,
    http_port: u16,
    username: &str,
    password: &str,
    ntp_host: &str,
    ntp_port: u16,
    interval_min: u32,
) -> Result<String, String> {
    let client = build_http_client(4000)?;
    let port = if http_port == 0 { 80 } else { http_port };
    let srv = if ntp_host.trim().is_empty() {
        "vn.pool.ntp.org"
    } else {
        ntp_host.trim()
    };
    let p = if ntp_port == 0 { 123 } else { ntp_port };
    let iv = interval_min.clamp(5, 10080);
    let url = format!(
        "http://{host}:{port}/cgi-bin/configManager.cgi?action=setConfig&NTP.Enable=true&NTP.Address={srv}&NTP.Port={p}&NTP.UpdatePeriod={iv}"
    );
    let resp = send_with_auth(&client, Method::GET, &url, username, password, None, None).await?;
    if resp.status().is_success() {
        let body = resp.text().await.unwrap_or_default();
        if body.to_lowercase().contains("error") {
            return Err(format!("Dahua CGI từ chối cấu hình NTP: {}", body.trim()));
        }
        Ok(format!("Đã bật NTP tự động ({srv}:{p}, chu kỳ {iv} phút) qua Dahua CGI"))
    } else {
        Err(format!("Dahua NTP HTTP {}", resp.status().as_u16()))
    }
}

/// Reads HDD status via Dahua CGI (`storageDevice.cgi?action=getDeviceAllInfo`).
pub async fn get_hdd_status(
    host: &str,
    http_port: u16,
    username: &str,
    password: &str,
) -> Result<String, String> {
    let client = build_http_client(4000)?;
    let port = if http_port == 0 { 80 } else { http_port };
    let url = format!("http://{host}:{port}/cgi-bin/storageDevice.cgi?action=getDeviceAllInfo");
    let resp = send_with_auth(&client, Method::GET, &url, username, password, None, None).await?;
    if !resp.status().is_success() {
        return Err(format!("Dahua storageDevice HTTP {}", resp.status().as_u16()));
    }
    resp.text().await.map_err(|e| e.to_string())
}

/// Reads DDNS settings via Dahua CGI (`configManager.cgi?action=getConfig&name=DDNS`).
pub async fn get_ddns(
    host: &str,
    http_port: u16,
    username: &str,
    password: &str,
) -> Result<String, String> {
    let client = build_http_client(3000)?;
    let port = if http_port == 0 { 80 } else { http_port };
    let url = format!("http://{host}:{port}/cgi-bin/configManager.cgi?action=getConfig&name=DDNS");
    let resp = send_with_auth(&client, Method::GET, &url, username, password, None, None).await?;
    if !resp.status().is_success() {
        return Err(format!("Dahua DDNS GET HTTP {}", resp.status().as_u16()));
    }
    resp.text().await.map_err(|e| e.to_string())
}

/// Updates DDNS client config via Dahua CGI.
pub async fn set_ddns(
    host: &str,
    http_port: u16,
    username: &str,
    password: &str,
    enabled: bool,
    provider: &str,
    hostname: &str,
    ddns_user: &str,
    ddns_pass: &str,
) -> Result<String, String> {
    let client = build_http_client(4000)?;
    let port = if http_port == 0 { 80 } else { http_port };
    let en = if enabled { "true" } else { "false" };
    let url = format!(
        "http://{host}:{port}/cgi-bin/configManager.cgi?action=setConfig&DDNS[0].Enable={en}&DDNS[0].Protocol={provider}&DDNS[0].HostName={hostname}&DDNS[0].UserName={ddns_user}&DDNS[0].Password={ddns_pass}"
    );
    let resp = send_with_auth(&client, Method::GET, &url, username, password, None, None).await?;
    if resp.status().is_success() {
        let body = resp.text().await.unwrap_or_default();
        if body.to_lowercase().contains("error") {
            return Err(format!("Dahua CGI từ chối DDNS: {}", body.trim()));
        }
        Ok(format!("Đã cập nhật DDNS ({provider} / {hostname}, enabled={en})"))
    } else {
        Err(format!("Dahua DDNS SET HTTP {}", resp.status().as_u16()))
    }
}

/// Reads XVR channel mode (`HDCVI`/`AHD`/`TVI`/`CVBS`/`IP`/`Auto`) via Dahua CGI.
pub async fn get_xvr_channel_types(
    host: &str,
    http_port: u16,
    username: &str,
    password: &str,
) -> Result<Vec<(u16, String)>, String> {
    let client = build_http_client(3500)?;
    let port = if http_port == 0 { 80 } else { http_port };
    let url = format!("http://{host}:{port}/cgi-bin/configManager.cgi?action=getConfig&name=ChannelType");
    let resp = send_with_auth(&client, Method::GET, &url, username, password, None, None).await?;
    if !resp.status().is_success() {
        return Err(format!("Dahua ChannelType GET HTTP {}", resp.status().as_u16()));
    }
    let body = resp.text().await.unwrap_or_default();
    let mut out = Vec::new();
    for line in body.lines() {
        if let Some(rest) = line.strip_prefix("table.ChannelType[") {
            if let Some((idx_s, val)) = rest.split_once("].Type=") {
                if let Ok(idx0) = idx_s.parse::<u16>() {
                    out.push((idx0 + 1, val.trim().to_string()));
                }
            }
        }
    }
    Ok(out)
}

/// Switches an XVR channel mode (`HDCVI`, `AHD`, `TVI`, `CVBS`, `IP`, `Auto`).
/// Note: many XVR firmwares require a reboot after switching Analog <-> IP.
pub async fn set_xvr_channel_type(
    host: &str,
    http_port: u16,
    username: &str,
    password: &str,
    channel_1based: u16,
    mode: &str,
) -> Result<String, String> {
    let client = build_http_client(4000)?;
    let port = if http_port == 0 { 80 } else { http_port };
    let idx0 = channel_1based.saturating_sub(1);
    let url = format!(
        "http://{host}:{port}/cgi-bin/configManager.cgi?action=setConfig&ChannelType[{idx0}].Type={mode}"
    );
    let resp = send_with_auth(&client, Method::GET, &url, username, password, None, None).await?;
    if resp.status().is_success() {
        let body = resp.text().await.unwrap_or_default();
        if body.to_lowercase().contains("error") {
            return Err(format!("Dahua XVR từ chối đổi chế độ kênh #{channel_1based}: {}", body.trim()));
        }
        Ok(format!("Đã chuyển kênh #{channel_1based} sang {mode} (lưu ý: một số đầu XVR cần khởi động lại để áp dụng)"))
    } else {
        Err(format!("Dahua ChannelType SET HTTP {}", resp.status().as_u16()))
    }
}

/// Updates OSD channel title on Dahua / KBVision / XVR via CGI (`ChannelTitle`).
pub async fn set_channel_title(
    host: &str,
    http_port: u16,
    username: &str,
    password: &str,
    channel_1based: u16,
    name: &str,
) -> Result<String, String> {
    let client = build_http_client(4000)?;
    let port = if http_port == 0 { 80 } else { http_port };
    let idx0 = channel_1based.saturating_sub(1);
    let encoded_name = name.trim().replace(' ', "%20");
    let url = format!(
        "http://{host}:{port}/cgi-bin/configManager.cgi?action=setConfig&ChannelTitle[{idx0}].Name={encoded_name}"
    );
    let resp = send_with_auth(&client, Method::GET, &url, username, password, None, None).await?;
    if resp.status().is_success() {
        let body = resp.text().await.unwrap_or_default();
        if body.to_lowercase().contains("error") {
            return Err(format!("Dahua CGI từ chối đổi tên kênh: {}", body.trim()));
        }
        Ok(format!("Đã đổi tên kênh #{channel_1based} → {}", name.trim()))
    } else {
        Err(format!("Dahua ChannelTitle SET HTTP {}", resp.status().as_u16()))
    }
}

/// Checks Dahua P2P Cloud status (`configManager.cgi?action=getConfig&name=T2UServer`).
pub async fn get_p2p_status(
    host: &str,
    http_port: u16,
    username: &str,
    password: &str,
) -> Result<String, String> {
    let client = build_http_client(3500)?;
    let port = if http_port == 0 { 80 } else { http_port };
    let url = format!("http://{host}:{port}/cgi-bin/configManager.cgi?action=getConfig&name=T2UServer");
    let resp = send_with_auth(&client, Method::GET, &url, username, password, None, None).await?;
    if !resp.status().is_success() {
        return Err(format!("Dahua P2P GET HTTP {}", resp.status().as_u16()));
    }
    resp.text().await.map_err(|e| e.to_string())
}

/// Reads Network & RTSP port configuration via Dahua CGI.
pub async fn get_network_ports(
    host: &str,
    http_port: u16,
    username: &str,
    password: &str,
) -> Result<String, String> {
    let client = build_http_client(3500)?;
    let port = if http_port == 0 { 80 } else { http_port };
    let u1 = format!("http://{host}:{port}/cgi-bin/configManager.cgi?action=getConfig&name=Network");
    let u2 = format!("http://{host}:{port}/cgi-bin/configManager.cgi?action=getConfig&name=RTSP");
    let net = match send_with_auth(&client, Method::GET, &u1, username, password, None, None).await {
        Ok(r) if r.status().is_success() => r.text().await.unwrap_or_default(),
        _ => String::new(),
    };
    let rtsp = match send_with_auth(&client, Method::GET, &u2, username, password, None, None).await {
        Ok(r) if r.status().is_success() => r.text().await.unwrap_or_default(),
        _ => String::new(),
    };
    if net.is_empty() && rtsp.is_empty() {
        return Err("Không đọc được cấu hình Network/RTSP qua Dahua CGI".to_string());
    }
    Ok(format!("{net}\n{rtsp}"))
}

/// Silences active Dahua/KBVision/XVR buzzer or alarm output via CGI.
pub async fn mute_buzzer(
    host: &str,
    http_port: u16,
    username: &str,
    password: &str,
) -> Result<String, String> {
    let client = build_http_client(3500)?;
    let port = if http_port == 0 { 80 } else { http_port };
    let urls = [
        format!("http://{host}:{port}/cgi-bin/alarm.cgi?action=stopAlarm"),
        format!("http://{host}:{port}/cgi-bin/configManager.cgi?action=setConfig&AlarmOut[0].Mode=0"),
        format!("http://{host}:{port}/cgi-bin/configManager.cgi?action=setConfig&Alarm[0].BuzzerEnable=false"),
    ];
    for url in urls {
        if let Ok(resp) = send_with_auth(&client, Method::GET, &url, username, password, None, None).await {
            if resp.status().is_success() {
                let body = resp.text().await.unwrap_or_default();
                if !body.to_lowercase().contains("error") {
                    return Ok(format!("Đã gửi lệnh tắt còi bíp / reset báo động trên {host} (Dahua CGI)"));
                }
            }
        }
    }
    Err("Đầu thu Dahua/KBVision không hỗ trợ tắt còi qua CGI.".to_string())
}

/// Reads recent system logs via Dahua CGI (`log.cgi?action=startFind` + `doFind`).
pub async fn get_system_logs(
    host: &str,
    http_port: u16,
    username: &str,
    password: &str,
    max_results: u16,
) -> Result<String, String> {
    let client = build_http_client(5000)?;
    let port = if http_port == 0 { 80 } else { http_port };
    let start_url = format!("http://{host}:{port}/cgi-bin/log.cgi?action=startFind");
    let r1 = send_with_auth(&client, Method::GET, &start_url, username, password, None, None).await?;
    if !r1.status().is_success() {
        return Err(format!("Dahua log startFind HTTP {}", r1.status().as_u16()));
    }
    let t1 = r1.text().await.unwrap_or_default();
    let token = t1
        .lines()
        .find_map(|l| l.strip_prefix("token=").map(|s| s.trim().to_string()))
        .ok_or_else(|| "Dahua log.cgi không trả về token".to_string())?;
    let count = max_results.clamp(1, 50);
    let do_url = format!("http://{host}:{port}/cgi-bin/log.cgi?action=doFind&token={token}&count={count}");
    let r2 = send_with_auth(&client, Method::GET, &do_url, username, password, None, None).await?;
    let body = r2.text().await.unwrap_or_default();
    let stop_url = format!("http://{host}:{port}/cgi-bin/log.cgi?action=stopFind&token={token}");
    let _ = send_with_auth(&client, Method::GET, &stop_url, username, password, None, None).await;
    Ok(body)
}

/// Reads Encode settings for a Dahua channel via CGI.
pub async fn get_encode_config(
    host: &str,
    http_port: u16,
    username: &str,
    password: &str,
    channel_1based: u16,
) -> Result<String, String> {
    let client = build_http_client(3500)?;
    let port = if http_port == 0 { 80 } else { http_port };
    let idx0 = channel_1based.saturating_sub(1);
    let url = format!("http://{host}:{port}/cgi-bin/configManager.cgi?action=getConfig&name=Encode[{idx0}]");
    let resp = send_with_auth(&client, Method::GET, &url, username, password, None, None).await?;
    if !resp.status().is_success() {
        return Err(format!("Dahua Encode GET HTTP {}", resp.status().as_u16()));
    }
    resp.text().await.map_err(|e| e.to_string())
}

/// Updates video codec (`H.264`/`H.265`) and/or bitrate on a Dahua MainFormat[0] channel.
pub async fn set_encode_config(
    host: &str,
    http_port: u16,
    username: &str,
    password: &str,
    channel_1based: u16,
    codec: Option<&str>,
    bitrate_kbps: Option<u32>,
) -> Result<String, String> {
    let client = build_http_client(4500)?;
    let port = if http_port == 0 { 80 } else { http_port };
    let idx0 = channel_1based.saturating_sub(1);
    let mut parts = Vec::new();
    if let Some(c) = codec {
        let c_norm = if c.contains("265") { "H.265" } else { "H.264" };
        parts.push(format!("Encode[{idx0}].MainFormat[0].Video.Compression={c_norm}"));
    }
    if let Some(br) = bitrate_kbps {
        parts.push(format!("Encode[{idx0}].MainFormat[0].Video.BitRate={}", br.clamp(128, 16384)));
    }
    if parts.is_empty() {
        return Err("Chưa truyền tham số codec hoặc bitrate cần đổi.".to_string());
    }
    let url = format!(
        "http://{host}:{port}/cgi-bin/configManager.cgi?action=setConfig&{}",
        parts.join("&")
    );
    let resp = send_with_auth(&client, Method::GET, &url, username, password, None, None).await?;
    if resp.status().is_success() {
        let body = resp.text().await.unwrap_or_default();
        if body.to_lowercase().contains("error") {
            return Err(format!("Dahua CGI từ chối Encode: {}", body.trim()));
        }
        Ok(format!("Đã cập nhật Encode kênh #{channel_1based} qua Dahua CGI"))
    } else {
        Err(format!("Dahua Encode SET HTTP {}", resp.status().as_u16()))
    }
}

/// Lists device user accounts via Dahua CGI (`userManager.cgi?action=getUserInfoAll`).
pub async fn get_users(
    host: &str,
    http_port: u16,
    username: &str,
    password: &str,
) -> Result<String, String> {
    let client = build_http_client(3500)?;
    let port = if http_port == 0 { 80 } else { http_port };
    let url = format!("http://{host}:{port}/cgi-bin/userManager.cgi?action=getUserInfoAll");
    let resp = send_with_auth(&client, Method::GET, &url, username, password, None, None).await?;
    if !resp.status().is_success() {
        return Err(format!("Dahua userManager HTTP {}", resp.status().as_u16()));
    }
    resp.text().await.map_err(|e| e.to_string())
}

/// Exports full config backup text via Dahua CGI (`configManager.cgi?action=getConfig&name=All`).
pub async fn backup_config(
    host: &str,
    http_port: u16,
    username: &str,
    password: &str,
) -> Result<Vec<u8>, String> {
    let client = build_http_client(12000)?;
    let port = if http_port == 0 { 80 } else { http_port };
    let url = format!("http://{host}:{port}/cgi-bin/configManager.cgi?action=getConfig&name=All");
    let resp = send_with_auth(&client, Method::GET, &url, username, password, None, None).await?;
    if !resp.status().is_success() {
        return Err(format!("Dahua backup HTTP {}", resp.status().as_u16()));
    }
    resp.bytes().await.map(|b| b.to_vec()).map_err(|e| e.to_string())
}


