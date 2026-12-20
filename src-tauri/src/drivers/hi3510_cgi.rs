//! Clean-room Hi3510 / CamHi / Danale-OEM HTTP CGI driver.
//! Many Danale, Zesic, J-Tech, ZOSI, and white-label HiSilicon IP cameras expose this local CGI API.

use crate::drivers::digest::{build_http_client, send_with_auth};
use crate::models::{Camera, PtzCommand};
use reqwest::Method;

/// Probes whether the camera responds to Hi3510 / CamHi HTTP CGI endpoints.
pub async fn probe_hi3510(
    ip: &str,
    http_port: u16,
    username: &str,
    password: &str,
) -> Option<String> {
    let client = build_http_client(1600).ok()?;
    let port = if http_port == 0 { 80 } else { http_port };
    let url = format!("http://{ip}:{port}/web/cgi-bin/hi3510/param.cgi?cmd=getserverinfo");
    let resp = send_with_auth(&client, Method::GET, &url, username, password, None, None)
        .await
        .ok()?;
    if resp.status().is_success() {
        let body = resp.text().await.unwrap_or_default();
        if body.contains("model=") || body.contains("softVersion=") || body.contains("var ") {
            let model = body
                .lines()
                .find(|l| l.contains("model="))
                .map(|l| l.replace("var ", "").replace('"', "").replace(';', "").trim().to_string())
                .unwrap_or_else(|| "Hi3510 / OEM".to_string());
            return Some(model);
        }
    }
    None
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

/// Sends PTZ commands via Hi3510 / CamHi HTTP CGI without requiring ONVIF.
pub async fn ptz_control(cam: &Camera, cmd: &PtzCommand) -> Result<String, String> {
    let client = build_http_client(2500)?;
    let port = if cam.onvif_port == 0 { 80 } else { cam.onvif_port };
    let speed = ((cmd.speed.clamp(0.1, 1.0)) * 63.0).round().clamp(1.0, 63.0) as u8;
    let effective_action = if cmd.action == "move" {
        direction_from_move(cmd.pan, cmd.tilt, cmd.zoom)
    } else {
        cmd.action.as_str()
    };

    let url = match effective_action {
        "goto_preset" => {
            let p = parse_preset_num(&cmd.preset);
            format!(
                "http://{}:{}/web/cgi-bin/hi3510/preset.cgi?-act=goto&-number={}",
                cam.ip, port, p
            )
        }
        "set_preset" => {
            let p = parse_preset_num(&cmd.preset);
            format!(
                "http://{}:{}/web/cgi-bin/hi3510/preset.cgi?-act=set&-number={}",
                cam.ip, port, p
            )
        }
        "home" => format!(
            "http://{}:{}/web/cgi-bin/hi3510/ptzctrl.cgi?-step=0&-act=home",
            cam.ip, port
        ),
        other => {
            let act = match other {
                "up" => "up",
                "down" => "down",
                "left" => "left",
                "right" => "right",
                "up_left" => "upleft",
                "up_right" => "upright",
                "down_left" => "downleft",
                "down_right" => "downright",
                "zoom_in" => "zoomin",
                "zoom_out" => "zoomout",
                _ => "stop",
            };
            format!(
                "http://{}:{}/web/cgi-bin/hi3510/ptzctrl.cgi?-step=0&-act={}&-speed={}",
                cam.ip, port, act, speed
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
        Ok(format!("Hi3510 CGI PTZ: {}", cmd.action))
    } else {
        Err(format!("Hi3510 CGI HTTP {}", resp.status().as_u16()))
    }
}

/// Captures a snapshot via `/tmpfs/auto.jpg` or `/cgi-bin/hi3510/snap.cgi`.
pub async fn capture_snapshot(cam: &Camera) -> Result<Vec<u8>, String> {
    let client = build_http_client(2500)?;
    let port = if cam.onvif_port == 0 { 80 } else { cam.onvif_port };
    for path in ["/tmpfs/auto.jpg", "/cgi-bin/hi3510/snap.cgi"] {
        let url = format!("http://{}:{}{}", cam.ip, port, path);
        if let Ok(resp) = send_with_auth(
            &client,
            Method::GET,
            &url,
            &cam.username,
            &cam.password,
            None,
            None,
        )
        .await
        {
            if resp.status().is_success() {
                if let Ok(bytes) = resp.bytes().await {
                    if bytes.len() >= 128 && bytes[0] == 0xFF && bytes[1] == 0xD8 {
                        return Ok(bytes.to_vec());
                    }
                }
            }
        }
    }
    Err("Hi3510 CGI không trả về JPEG".to_string())
}
