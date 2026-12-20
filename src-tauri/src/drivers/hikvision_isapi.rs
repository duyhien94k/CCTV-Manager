//! Clean-room Hikvision ISAPI driver (HTTP/XML with Digest Auth).
//! Works on Hikvision, HiLook, OEM Hikvision, and selected EZVIZ LAN devices without ONVIF.

use crate::drivers::digest::{build_http_client, send_with_auth};
use crate::models::{Camera, PtzCommand};
use reqwest::Method;

#[derive(Debug, Clone)]
pub struct IsapiDeviceInfo {
    pub device_name: String,
    pub model: String,
    #[allow(dead_code)]
    pub serial: String,
}

fn extract_xml_tag(xml: &str, tag: &str) -> String {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    if let Some(s) = xml.find(&open) {
        let rest = &xml[s + open.len()..];
        if let Some(e) = rest.find(&close) {
            return rest[..e].trim().to_string();
        }
    }
    String::new()
}

/// Probes whether the target speaks Hikvision ISAPI (`/ISAPI/System/deviceInfo`).
pub async fn probe_isapi(
    ip: &str,
    http_port: u16,
    username: &str,
    password: &str,
) -> Option<IsapiDeviceInfo> {
    let client = build_http_client(1800).ok()?;
    let port = if http_port == 0 { 80 } else { http_port };
    let url = format!("http://{ip}:{port}/ISAPI/System/deviceInfo");
    let resp = send_with_auth(&client, Method::GET, &url, username, password, None, None)
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let body = resp.text().await.ok()?;
    if !body.contains("DeviceInfo") && !body.contains("deviceName") && !body.contains("model") {
        return None;
    }
    Some(IsapiDeviceInfo {
        device_name: extract_xml_tag(&body, "deviceName"),
        model: extract_xml_tag(&body, "model"),
        serial: extract_xml_tag(&body, "serialNumber"),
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

/// Sends PTZ ContinuousMove / Preset / Home command over Hikvision ISAPI (no ONVIF needed).
pub async fn ptz_control(cam: &Camera, cmd: &PtzCommand) -> Result<String, String> {
    let client = build_http_client(3000)?;
    let port = if cam.onvif_port == 0 { 80 } else { cam.onvif_port };
    let ch = cam.channel.max(1);
    let spd = ((cmd.speed.clamp(0.1, 1.0)) * 100.0).round() as i32;

    match cmd.action.as_str() {
        "goto_preset" => {
            let preset = parse_preset_num(&cmd.preset);
            let url = format!(
                "http://{}:{}/ISAPI/PTZCtrl/channels/{}/presets/{}/goto",
                cam.ip, port, ch, preset
            );
            let resp = send_with_auth(
                &client,
                Method::PUT,
                &url,
                &cam.username,
                &cam.password,
                Some(String::new()),
                Some("application/xml"),
            )
            .await?;
            if resp.status().is_success() {
                Ok(format!("ISAPI: Đã gọi Preset {preset}"))
            } else {
                Err(format!("ISAPI Preset HTTP {}", resp.status().as_u16()))
            }
        }
        "set_preset" => {
            let preset = parse_preset_num(&cmd.preset);
            let url = format!(
                "http://{}:{}/ISAPI/PTZCtrl/channels/{}/presets/{}",
                cam.ip, port, ch, preset
            );
            let xml = format!(
                r#"<?xml version="1.0" encoding="UTF-8"?><PTZPreset version="2.0" xmlns="http://www.hikvision.com/ver20/XMLSchema"><id>{preset}</id><presetName>Preset {preset}</presetName></PTZPreset>"#
            );
            let resp = send_with_auth(
                &client,
                Method::PUT,
                &url,
                &cam.username,
                &cam.password,
                Some(xml),
                Some("application/xml"),
            )
            .await?;
            if resp.status().is_success() {
                Ok(format!("ISAPI: Đã lưu Preset {preset}"))
            } else {
                Err(format!("ISAPI SetPreset HTTP {}", resp.status().as_u16()))
            }
        }
        "home" => {
            let url = format!(
                "http://{}:{}/ISAPI/PTZCtrl/channels/{}/homeposition/goto",
                cam.ip, port, ch
            );
            let resp = send_with_auth(
                &client,
                Method::PUT,
                &url,
                &cam.username,
                &cam.password,
                Some(String::new()),
                Some("application/xml"),
            )
            .await?;
            if resp.status().is_success() {
                Ok("ISAPI: Đã đưa camera về Home".to_string())
            } else {
                Err(format!("ISAPI Home HTTP {}", resp.status().as_u16()))
            }
        }
        other => {
            let (pan, tilt, zoom) = match other {
                "move" => (
                    (cmd.pan.clamp(-1.0, 1.0) * (spd as f32)).round() as i32,
                    (cmd.tilt.clamp(-1.0, 1.0) * (spd as f32)).round() as i32,
                    (cmd.zoom.clamp(-1.0, 1.0) * (spd as f32)).round() as i32,
                ),
                "left" => (-spd, 0, 0),
                "right" => (spd, 0, 0),
                "up" => (0, spd, 0),
                "down" => (0, -spd, 0),
                "up_left" => (-spd, spd, 0),
                "up_right" => (spd, spd, 0),
                "down_left" => (-spd, -spd, 0),
                "down_right" => (spd, -spd, 0),
                "zoom_in" => (0, 0, spd),
                "zoom_out" => (0, 0, -spd),
                _ => (0, 0, 0),
            };
            let url = format!(
                "http://{}:{}/ISAPI/PTZCtrl/channels/{}/continuous",
                cam.ip, port, ch
            );
            let xml = format!(
                r#"<?xml version="1.0" encoding="UTF-8"?><PTZData version="2.0" xmlns="http://www.hikvision.com/ver20/XMLSchema"><pan>{pan}</pan><tilt>{tilt}</tilt><zoom>{zoom}</zoom></PTZData>"#
            );
            let resp = send_with_auth(
                &client,
                Method::PUT,
                &url,
                &cam.username,
                &cam.password,
                Some(xml),
                Some("application/xml"),
            )
            .await?;
            if resp.status().is_success() {
                Ok(format!("ISAPI PTZ: {other}"))
            } else {
                Err(format!("ISAPI PTZ HTTP {}", resp.status().as_u16()))
            }
        }
    }
}

/// Lists NVR proxy/streaming channels via Hikvision ISAPI (`/ISAPI/ContentMgmt/InputProxy/channels`).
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
    let mut out = Vec::new();
    for path in [
        "/ISAPI/ContentMgmt/InputProxy/channels",
        "/ISAPI/System/Video/inputs/channels",
    ] {
        let url = format!("http://{host}:{port}{path}");
        if let Ok(resp) = send_with_auth(&client, Method::GET, &url, username, password, None, None).await {
            if resp.status().is_success() {
                if let Ok(xml) = resp.text().await {
                    for block in xml.split("<InputProxyChannel").skip(1) {
                        let id_s = extract_xml_tag(block, "id");
                        let name = extract_xml_tag(block, "name");
                        if let Ok(ch) = id_s.parse::<u16>() {
                            out.push((ch, if name.is_empty() { format!("CH{ch:02}") } else { name }));
                        }
                    }
                    if out.is_empty() {
                        for block in xml.split("<VideoInputChannel").skip(1) {
                            let id_s = extract_xml_tag(block, "id");
                            let name = extract_xml_tag(block, "name");
                            if let Ok(ch) = id_s.parse::<u16>() {
                                out.push((ch, if name.is_empty() { format!("CH{ch:02}") } else { name }));
                            }
                        }
                    }
                    if !out.is_empty() {
                        break;
                    }
                }
            }
        }
    }
    out
}

/// Captures a live JPEG snapshot directly via Hikvision ISAPI (much faster than RTSP decode).
pub async fn capture_snapshot(cam: &Camera) -> Result<Vec<u8>, String> {
    let client = build_http_client(3000)?;
    let port = if cam.onvif_port == 0 { 80 } else { cam.onvif_port };
    let ch = cam.channel.max(1);
    let url = format!(
        "http://{}:{}/ISAPI/Streaming/channels/{}01/picture",
        cam.ip, port, ch
    );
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
        return Err(format!("ISAPI Snapshot HTTP {}", resp.status().as_u16()));
    }
    let bytes = resp.bytes().await.map_err(|e| e.to_string())?;
    if bytes.len() < 128 || bytes[0] != 0xFF || bytes[1] != 0xD8 {
        return Err("ISAPI không trả về ảnh JPEG hợp lệ".to_string());
    }
    Ok(bytes.to_vec())
}

/// Reads current device time mode, local time, and timezone via ISAPI (with PSIA fallback for legacy recorders).
pub async fn get_time_info(
    host: &str,
    http_port: u16,
    username: &str,
    password: &str,
) -> Result<serde_json::Value, String> {
    let client = build_http_client(3000)?;
    let port = if http_port == 0 { 80 } else { http_port };
    for path in ["/ISAPI/System/time", "/PSIA/System/time"] {
        let url = format!("http://{host}:{port}{path}");
        if let Ok(resp) = send_with_auth(&client, Method::GET, &url, username, password, None, None).await {
            if resp.status().is_success() {
                let xml = resp.text().await.unwrap_or_default();
                return Ok(serde_json::json!({
                    "protocol": if path.starts_with("/PSIA") { "psia" } else { "isapi" },
                    "time_mode": extract_xml_tag(&xml, "timeMode"),
                    "local_time": extract_xml_tag(&xml, "localTime"),
                    "time_zone": extract_xml_tag(&xml, "timeZone"),
                }));
            }
        }
    }
    Err("Không đọc được thời gian từ thiết bị Hikvision (ISAPI/PSIA)".to_string())
}

/// Enables automatic Internet NTP sync (prevents clock reset on dead CMOS battery).
pub async fn set_ntp_config(
    host: &str,
    http_port: u16,
    username: &str,
    password: &str,
    ntp_host: &str,
    ntp_port: u16,
    interval_min: u32,
    timezone_posix: &str,
) -> Result<String, String> {
    let client = build_http_client(4000)?;
    let port = if http_port == 0 { 80 } else { http_port };
    let tz = if timezone_posix.trim().is_empty() {
        "CST-7:00:00"
    } else {
        timezone_posix.trim()
    };
    let time_url = format!("http://{host}:{port}/ISAPI/System/time");
    let time_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><Time version="2.0" xmlns="http://www.hikvision.com/ver20/XMLSchema"><timeMode>NTP</timeMode><timeZone>{tz}</timeZone></Time>"#
    );
    let r1 = send_with_auth(
        &client,
        Method::PUT,
        &time_url,
        username,
        password,
        Some(time_xml),
        Some("application/xml"),
    )
    .await?;
    if !r1.status().is_success() {
        return Err(format!("ISAPI bật timeMode=NTP HTTP {}", r1.status().as_u16()));
    }

    let srv = if ntp_host.trim().is_empty() {
        "vn.pool.ntp.org"
    } else {
        ntp_host.trim()
    };
    let p = if ntp_port == 0 { 123 } else { ntp_port };
    let iv = interval_min.clamp(5, 10080);
    let ntp_url = format!("http://{host}:{port}/ISAPI/System/time/ntpServers/1");
    let ntp_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><NTPServer version="2.0" xmlns="http://www.hikvision.com/ver20/XMLSchema"><id>1</id><addressingFormatType>hostname</addressingFormatType><hostName>{srv}</hostName><portNo>{p}</portNo><synchronizeInterval>{iv}</synchronizeInterval></NTPServer>"#
    );
    let r2 = send_with_auth(
        &client,
        Method::PUT,
        &ntp_url,
        username,
        password,
        Some(ntp_xml),
        Some("application/xml"),
    )
    .await?;
    if !r2.status().is_success() {
        return Err(format!("ISAPI cấu hình NTPServer HTTP {}", r2.status().as_u16()));
    }
    Ok(format!("Đã bật NTP tự động ({srv}:{p}, chu kỳ {iv} phút, TZ={tz})"))
}

/// Lists HDD health/capacity status via Hikvision ISAPI (`/ISAPI/ContentMgmt/Storage/hdd`).
pub async fn get_hdd_status(
    host: &str,
    http_port: u16,
    username: &str,
    password: &str,
) -> Result<Vec<serde_json::Value>, String> {
    let client = build_http_client(3500)?;
    let port = if http_port == 0 { 80 } else { http_port };
    let url = format!("http://{host}:{port}/ISAPI/ContentMgmt/Storage/hdd");
    let resp = send_with_auth(&client, Method::GET, &url, username, password, None, None).await?;
    if !resp.status().is_success() {
        return Err(format!("ISAPI Storage/hdd HTTP {}", resp.status().as_u16()));
    }
    let xml = resp.text().await.unwrap_or_default();
    let mut out = Vec::new();
    for block in xml.split("<hdd>").skip(1) {
        out.push(serde_json::json!({
            "id": extract_xml_tag(block, "id"),
            "name": extract_xml_tag(block, "hddName"),
            "status": extract_xml_tag(block, "status"),
            "capacity_mb": extract_xml_tag(block, "capacity").parse::<u64>().unwrap_or(0),
            "free_mb": extract_xml_tag(block, "freeSpace").parse::<u64>().unwrap_or(0),
            "type": extract_xml_tag(block, "hddType"),
        }));
    }
    Ok(out)
}

/// Formats an HDD on Hikvision NVR/DVR (`PUT /ISAPI/ContentMgmt/Storage/hdd/{id}/format`).
pub async fn format_hdd(
    host: &str,
    http_port: u16,
    username: &str,
    password: &str,
    hdd_id: &str,
) -> Result<String, String> {
    let client = build_http_client(10000)?;
    let port = if http_port == 0 { 80 } else { http_port };
    let url = format!("http://{host}:{port}/ISAPI/ContentMgmt/Storage/hdd/{hdd_id}/format");
    let resp = send_with_auth(
        &client,
        Method::PUT,
        &url,
        username,
        password,
        Some(String::new()),
        Some("application/xml"),
    )
    .await?;
    if resp.status().is_success() {
        Ok(format!("Đã gửi lệnh format ổ cứng #{hdd_id} trên đầu thu {host}"))
    } else {
        Err(format!("ISAPI format HDD HTTP {}", resp.status().as_u16()))
    }
}

/// Reads DDNS client settings via ISAPI (`/ISAPI/System/Network/DDNS/1`).
pub async fn get_ddns(
    host: &str,
    http_port: u16,
    username: &str,
    password: &str,
) -> Result<serde_json::Value, String> {
    let client = build_http_client(3000)?;
    let port = if http_port == 0 { 80 } else { http_port };
    let url = format!("http://{host}:{port}/ISAPI/System/Network/DDNS/1");
    let resp = send_with_auth(&client, Method::GET, &url, username, password, None, None).await?;
    if !resp.status().is_success() {
        return Err(format!("ISAPI DDNS GET HTTP {}", resp.status().as_u16()));
    }
    let xml = resp.text().await.unwrap_or_default();
    Ok(serde_json::json!({
        "enabled": extract_xml_tag(&xml, "enabled").eq_ignore_ascii_case("true"),
        "provider": extract_xml_tag(&xml, "provider"),
        "server_address": extract_xml_tag(&xml, "serverAddress"),
        "hostname": extract_xml_tag(&xml, "hostName"),
        "username": extract_xml_tag(&xml, "userName"),
    }))
}

/// Writes DDNS client settings via ISAPI (`/ISAPI/System/Network/DDNS/1`).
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
    let url = format!("http://{host}:{port}/ISAPI/System/Network/DDNS/1");
    let en = if enabled { "true" } else { "false" };
    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><DDNS version="2.0" xmlns="http://www.hikvision.com/ver20/XMLSchema"><id>1</id><enabled>{en}</enabled><provider>{provider}</provider><hostName>{hostname}</hostName><userName>{ddns_user}</userName><password>{ddns_pass}</password></DDNS>"#
    );
    let resp = send_with_auth(
        &client,
        Method::PUT,
        &url,
        username,
        password,
        Some(xml),
        Some("application/xml"),
    )
    .await?;
    if resp.status().is_success() {
        Ok(format!("Đã cập nhật DDNS ({provider} / {hostname}, enabled={en})"))
    } else {
        Err(format!("ISAPI DDNS PUT HTTP {}", resp.status().as_u16()))
    }
}

/// Updates OSD channel title on Hikvision NVR/DVR/IPC (`/ISAPI/System/Video/inputs/channels/{ch}`).
pub async fn set_channel_name(
    host: &str,
    http_port: u16,
    username: &str,
    password: &str,
    channel: u16,
    name: &str,
) -> Result<String, String> {
    let client = build_http_client(4000)?;
    let port = if http_port == 0 { 80 } else { http_port };
    let ch = channel.max(1);
    let url = format!("http://{host}:{port}/ISAPI/System/Video/inputs/channels/{ch}");
    let get_r = send_with_auth(&client, Method::GET, &url, username, password, None, None).await?;
    let body = if get_r.status().is_success() {
        let xml = get_r.text().await.unwrap_or_default();
        if let (Some(s), Some(e)) = (xml.find("<name>"), xml.find("</name>")) {
            format!("{}{}{}", &xml[..s + 6], name.trim(), &xml[e..])
        } else {
            format!(
                r#"<?xml version="1.0" encoding="UTF-8"?><VideoInputChannel version="2.0" xmlns="http://www.hikvision.com/ver20/XMLSchema"><id>{ch}</id><name>{}</name></VideoInputChannel>"#,
                name.trim()
            )
        }
    } else {
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><VideoInputChannel version="2.0" xmlns="http://www.hikvision.com/ver20/XMLSchema"><id>{ch}</id><name>{}</name></VideoInputChannel>"#,
            name.trim()
        )
    };
    let resp = send_with_auth(&client, Method::PUT, &url, username, password, Some(body), Some("application/xml")).await?;
    if resp.status().is_success() {
        Ok(format!("Đã đổi tên kênh #{ch} → {}", name.trim()))
    } else {
        Err(format!("ISAPI đổi tên kênh HTTP {}", resp.status().as_u16()))
    }
}

/// Checks Hik-Connect / EZVIZ P2P Cloud status via ISAPI.
pub async fn get_p2p_status(
    host: &str,
    http_port: u16,
    username: &str,
    password: &str,
) -> Result<serde_json::Value, String> {
    let client = build_http_client(3500)?;
    let port = if http_port == 0 { 80 } else { http_port };
    for path in ["/ISAPI/System/Network/EZVIZ", "/ISAPI/System/Network/Platform"] {
        let url = format!("http://{host}:{port}{path}");
        if let Ok(resp) = send_with_auth(&client, Method::GET, &url, username, password, None, None).await {
            if resp.status().is_success() {
                let xml = resp.text().await.unwrap_or_default();
                return Ok(serde_json::json!({
                    "protocol": "isapi",
                    "enabled": extract_xml_tag(&xml, "enabled").eq_ignore_ascii_case("true"),
                    "register_status": extract_xml_tag(&xml, "registerStatus"),
                    "server_address": extract_xml_tag(&xml, "serverAddress"),
                }));
            }
        }
    }
    Err("Không đọc được trạng thái P2P Cloud qua ISAPI".to_string())
}

/// Reads HTTP/HTTPS/RTSP/SDK service ports via `/ISAPI/Security/adminAccesses`.
pub async fn get_network_ports(
    host: &str,
    http_port: u16,
    username: &str,
    password: &str,
) -> Result<Vec<serde_json::Value>, String> {
    let client = build_http_client(3500)?;
    let port = if http_port == 0 { 80 } else { http_port };
    let url = format!("http://{host}:{port}/ISAPI/Security/adminAccesses");
    let resp = send_with_auth(&client, Method::GET, &url, username, password, None, None).await?;
    if !resp.status().is_success() {
        return Err(format!("ISAPI adminAccesses HTTP {}", resp.status().as_u16()));
    }
    let xml = resp.text().await.unwrap_or_default();
    let mut out = Vec::new();
    for block in xml.split("<AdminAccessProtocol>").skip(1) {
        out.push(serde_json::json!({
            "protocol": extract_xml_tag(block, "protocol"),
            "port": extract_xml_tag(block, "portNo").parse::<u16>().unwrap_or(0),
            "enabled": !extract_xml_tag(block, "enabled").eq_ignore_ascii_case("false"),
        }));
    }
    Ok(out)
}

/// Silences active NVR/DVR alarm buzzer via ISAPI (`/ISAPI/System/IO/outputs/1/trigger` or `/ISAPI/System/alarm/buzzer`).
pub async fn mute_buzzer(
    host: &str,
    http_port: u16,
    username: &str,
    password: &str,
) -> Result<String, String> {
    let client = build_http_client(3500)?;
    let port = if http_port == 0 { 80 } else { http_port };
    let attempts = [
        (
            Method::PUT,
            "/ISAPI/System/IO/outputs/1/trigger",
            r#"<?xml version="1.0" encoding="UTF-8"?><IOPortData version="2.0" xmlns="http://www.hikvision.com/ver20/XMLSchema"><outputState>low</outputState></IOPortData>"#,
        ),
        (
            Method::PUT,
            "/ISAPI/System/Audio/AudioOut/channels/1",
            r#"<?xml version="1.0" encoding="UTF-8"?><AudioOut version="2.0" xmlns="http://www.hikvision.com/ver20/XMLSchema"><id>1</id><AudioOutVolumelist><AudioOutVlome><type>audioOutput</type><volume>0</volume></AudioOutVlome></AudioOutVolumelist></AudioOut>"#,
        ),
        (
            Method::PUT,
            "/ISAPI/Event/triggers/buzzer/stop",
            "",
        ),
    ];
    for (method, path, body) in attempts {
        let url = format!("http://{host}:{port}{path}");
        let b_opt = if body.is_empty() { None } else { Some(body.to_string()) };
        let ct_opt = if body.is_empty() { None } else { Some("application/xml") };
        if let Ok(resp) = send_with_auth(&client, method, &url, username, password, b_opt, ct_opt).await {
            if resp.status().is_success() {
                return Ok(format!("Đã gửi lệnh tắt còi bíp / reset cảnh báo trên {host} (ISAPI)"));
            }
        }
    }
    Err("Thiết bị Hikvision không hỗ trợ tắt còi qua ISAPI hoặc không có báo động đang kêu.".to_string())
}

/// Searches recent system logs via Hikvision ISAPI (`POST /ISAPI/ContentMgmt/logSearch`).
pub async fn get_system_logs(
    host: &str,
    http_port: u16,
    username: &str,
    password: &str,
    max_results: u16,
) -> Result<Vec<serde_json::Value>, String> {
    let client = build_http_client(4500)?;
    let port = if http_port == 0 { 80 } else { http_port };
    let search_id = uuid::Uuid::new_v4().to_string();
    let now = chrono::Utc::now();
    let start = (now - chrono::Duration::days(7)).format("%Y-%m-%dT%H:%M:%SZ");
    let end = now.format("%Y-%m-%dT%H:%M:%SZ");
    let max_n = max_results.clamp(1, 50);
    let body = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><CMSearchDescription version="2.0" xmlns="http://www.hikvision.com/ver20/XMLSchema"><searchID>{search_id}</searchID><metaId>log.hikvision.com/All</metaId><timeSpanList><timeSpan><startTime>{start}</startTime><endTime>{end}</endTime></timeSpan></timeSpanList><maxResults>{max_n}</maxResults><searchResultPostion>0</searchResultPostion></CMSearchDescription>"#
    );
    let url = format!("http://{host}:{port}/ISAPI/ContentMgmt/logSearch");
    let resp = send_with_auth(
        &client,
        Method::POST,
        &url,
        username,
        password,
        Some(body),
        Some("application/xml"),
    )
    .await?;
    if !resp.status().is_success() {
        return Err(format!("ISAPI logSearch HTTP {}", resp.status().as_u16()));
    }
    let xml = resp.text().await.unwrap_or_default();
    let mut out = Vec::new();
    for block in xml.split("<searchMatchItem>").skip(1) {
        out.push(serde_json::json!({
            "time": extract_xml_tag(block, "StartDateTime"),
            "meta_id": extract_xml_tag(block, "metaId"),
            "local_id": extract_xml_tag(block, "localId"),
            "user": extract_xml_tag(block, "userName"),
            "ip": extract_xml_tag(block, "ipAddress"),
            "addition": extract_xml_tag(block, "additionalInformation"),
        }));
    }
    Ok(out)
}

/// Reads video encode parameters for a channel (`101` main / `102` sub).
pub async fn get_encode_config(
    host: &str,
    http_port: u16,
    username: &str,
    password: &str,
    channel: u16,
) -> Result<serde_json::Value, String> {
    let client = build_http_client(3500)?;
    let port = if http_port == 0 { 80 } else { http_port };
    let stream_id = channel.max(1) * 100 + 1;
    let url = format!("http://{host}:{port}/ISAPI/Streaming/channels/{stream_id}");
    let resp = send_with_auth(&client, Method::GET, &url, username, password, None, None).await?;
    if !resp.status().is_success() {
        return Err(format!("ISAPI Streaming/channels/{stream_id} HTTP {}", resp.status().as_u16()));
    }
    let xml = resp.text().await.unwrap_or_default();
    Ok(serde_json::json!({
        "channel": channel.max(1),
        "stream_id": stream_id,
        "codec": extract_xml_tag(&xml, "videoCodecType"),
        "width": extract_xml_tag(&xml, "videoResolutionWidth").parse::<u32>().unwrap_or(0),
        "height": extract_xml_tag(&xml, "videoResolutionHeight").parse::<u32>().unwrap_or(0),
        "bitrate_kbps": extract_xml_tag(&xml, "constantBitRate").parse::<u32>().unwrap_or(0),
        "max_bitrate_kbps": extract_xml_tag(&xml, "vbrUpperCap").parse::<u32>().unwrap_or(0),
        "fps_raw": extract_xml_tag(&xml, "maxFrameRate").parse::<u32>().unwrap_or(0),
    }))
}

/// Updates video codec (`H.264`/`H.265`) and/or bitrate on a Hikvision stream channel.
pub async fn set_encode_config(
    host: &str,
    http_port: u16,
    username: &str,
    password: &str,
    channel: u16,
    codec: Option<&str>,
    bitrate_kbps: Option<u32>,
) -> Result<String, String> {
    let client = build_http_client(4500)?;
    let port = if http_port == 0 { 80 } else { http_port };
    let stream_id = channel.max(1) * 100 + 1;
    let url = format!("http://{host}:{port}/ISAPI/Streaming/channels/{stream_id}");
    let get_r = send_with_auth(&client, Method::GET, &url, username, password, None, None).await?;
    if !get_r.status().is_success() {
        return Err(format!("ISAPI đọc encode kênh #{channel} HTTP {}", get_r.status().as_u16()));
    }
    let mut xml = get_r.text().await.unwrap_or_default();
    let replace_tag = |src: &str, tag: &str, val: &str| -> String {
        let open = format!("<{tag}>");
        let close = format!("</{tag}>");
        if let (Some(s), Some(e)) = (src.find(&open), src.find(&close)) {
            if e > s + open.len() {
                return format!("{}{}{}", &src[..s + open.len()], val, &src[e..]);
            }
        }
        src.to_string()
    };
    if let Some(c) = codec {
        let c_norm = if c.contains("265") { "H.265" } else { "H.264" };
        xml = replace_tag(&xml, "videoCodecType", c_norm);
    }
    if let Some(br) = bitrate_kbps {
        let br_s = br.clamp(128, 16384).to_string();
        xml = replace_tag(&xml, "constantBitRate", &br_s);
        xml = replace_tag(&xml, "vbrUpperCap", &br_s);
    }
    let put_r = send_with_auth(&client, Method::PUT, &url, username, password, Some(xml), Some("application/xml")).await?;
    if put_r.status().is_success() {
        Ok(format!("Đã cập nhật Encode kênh #{channel} (stream {stream_id})"))
    } else {
        Err(format!("ISAPI PUT encode HTTP {}", put_r.status().as_u16()))
    }
}

/// Lists device user accounts via ISAPI (`/ISAPI/Security/users`).
pub async fn get_users(
    host: &str,
    http_port: u16,
    username: &str,
    password: &str,
) -> Result<Vec<serde_json::Value>, String> {
    let client = build_http_client(3500)?;
    let port = if http_port == 0 { 80 } else { http_port };
    let url = format!("http://{host}:{port}/ISAPI/Security/users");
    let resp = send_with_auth(&client, Method::GET, &url, username, password, None, None).await?;
    if !resp.status().is_success() {
        return Err(format!("ISAPI Security/users HTTP {}", resp.status().as_u16()));
    }
    let xml = resp.text().await.unwrap_or_default();
    let mut out = Vec::new();
    for block in xml.split("<User>").skip(1) {
        out.push(serde_json::json!({
            "id": extract_xml_tag(block, "id"),
            "username": extract_xml_tag(block, "userName"),
            "level": extract_xml_tag(block, "userLevel"),
        }));
    }
    Ok(out)
}

/// Downloads raw device configuration backup (`/ISAPI/System/configurationData`).
pub async fn backup_config(
    host: &str,
    http_port: u16,
    username: &str,
    password: &str,
) -> Result<Vec<u8>, String> {
    let client = build_http_client(12000)?;
    let port = if http_port == 0 { 80 } else { http_port };
    let url = format!("http://{host}:{port}/ISAPI/System/configurationData");
    let resp = send_with_auth(&client, Method::GET, &url, username, password, None, None).await?;
    if !resp.status().is_success() {
        return Err(format!("ISAPI backup configurationData HTTP {}", resp.status().as_u16()));
    }
    resp.bytes().await.map(|b| b.to_vec()).map_err(|e| e.to_string())
}


