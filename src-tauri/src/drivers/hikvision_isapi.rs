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
