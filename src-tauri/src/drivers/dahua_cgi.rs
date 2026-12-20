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
