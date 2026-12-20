//! Clean-room pure-Rust XMeye / iCSee / Xiongmai DVRIP (NETIP) TCP 34567 PTZ driver.
//! Speaks the open-documented DVRIP JSON-over-TCP framing without any proprietary SDK binary.

use crate::drivers::digest::md5_hex;
use crate::models::{Camera, PtzCommand};
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

const MSG_LOGIN_REQ2: u16 = 1000;
const MSG_PTZ_REQ: u16 = 1400;

/// Standard Sofia 8-character password hash used by DVRIP/NETIP devices.
fn sofia_hash(password: &str) -> String {
    const TABLE: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
    let digest_hex = md5_hex(password.as_bytes());
    let digest = hex::decode(digest_hex).unwrap_or_else(|_| vec![0u8; 16]);
    let mut out = String::with_capacity(8);
    for i in 0..8 {
        let sum = (digest[i * 2] as usize) + (digest[i * 2 + 1] as usize);
        out.push(TABLE[sum % TABLE.len()] as char);
    }
    out
}

fn build_dvrip_packet(session_id: u32, seq: u32, msg_id: u16, json_body: &str) -> Vec<u8> {
    let payload = json_body.as_bytes();
    let mut pkt = Vec::with_capacity(20 + payload.len());
    pkt.push(0xFF); // Head flag
    pkt.push(0x00); // Version
    pkt.extend_from_slice(&[0x00, 0x00]); // Reserved
    pkt.extend_from_slice(&session_id.to_le_bytes());
    pkt.extend_from_slice(&seq.to_le_bytes());
    pkt.push(0x00); // Total packets
    pkt.push(0x00); // Current packet
    pkt.extend_from_slice(&msg_id.to_le_bytes());
    pkt.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    pkt.extend_from_slice(payload);
    pkt
}

fn read_dvrip_response(stream: &mut TcpStream) -> Result<(u32, serde_json::Value), String> {
    let mut hdr = [0u8; 20];
    stream
        .read_exact(&mut hdr)
        .map_err(|e| format!("DVRIP đọc header lỗi: {e}"))?;
    if hdr[0] != 0xFF {
        return Err("DVRIP header không hợp lệ".to_string());
    }
    let session_id = u32::from_le_bytes([hdr[4], hdr[5], hdr[6], hdr[7]]);
    let data_len = u32::from_le_bytes([hdr[16], hdr[17], hdr[18], hdr[19]]) as usize;
    let mut body = vec![0u8; data_len.min(65536)];
    if data_len > 0 && data_len <= 65536 {
        stream
            .read_exact(&mut body)
            .map_err(|e| format!("DVRIP đọc payload lỗi: {e}"))?;
    }
    let text = String::from_utf8_lossy(&body)
        .trim_end_matches('\0')
        .trim()
        .to_string();
    let val = serde_json::from_str::<serde_json::Value>(&text)
        .unwrap_or_else(|_| serde_json::json!({ "raw": text }));
    Ok((session_id, val))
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

/// Sends PTZ command over XMeye / Xiongmai DVRIP TCP 34567 (`OPPTZControl`).
pub fn ptz_control_sync(cam: &Camera, cmd: &PtzCommand) -> Result<String, String> {
    let port = if cam.port == 554 || cam.port == 0 {
        34567
    } else {
        cam.port
    };
    let target = format!("{}:{port}", cam.ip.trim());
    let addr = target
        .to_socket_addrs()
        .map_err(|e| format!("DVRIP địa chỉ lỗi: {e}"))?
        .next()
        .ok_or_else(|| "Không phân giải được địa chỉ DVRIP".to_string())?;

    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(1200))
        .map_err(|e| format!("DVRIP không kết nối được cổng {port}: {e}"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_millis(1500)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(1200)));

    let user = if cam.username.trim().is_empty() {
        "admin"
    } else {
        cam.username.trim()
    };
    let pass_hash = sofia_hash(&cam.password);
    let login_json = serde_json::json!({
        "EncryptType": "MD5",
        "LoginType": "DVRIP-Web",
        "PassWord": pass_hash,
        "UserName": user
    })
    .to_string();

    let login_pkt = build_dvrip_packet(0, 0, MSG_LOGIN_REQ2, &login_json);
    stream
        .write_all(&login_pkt)
        .map_err(|e| format!("DVRIP gửi login lỗi: {e}"))?;
    let (session_id, login_val) = read_dvrip_response(&mut stream)?;
    let ret = login_val["Ret"].as_i64().unwrap_or(0);
    if ret != 100 && session_id == 0 {
        return Err(format!("DVRIP đăng nhập thất bại (Ret={ret})"));
    }

    let ch = cam.channel.saturating_sub(1);
    let speed = ((cmd.speed.clamp(0.1, 1.0)) * 8.0).round().clamp(1.0, 8.0) as u32;
    let effective = if cmd.action == "move" {
        direction_from_move(cmd.pan, cmd.tilt, cmd.zoom)
    } else {
        cmd.action.as_str()
    };

    let (dvrip_cmd, step, preset) = match effective {
        "up" => ("DirectionUp", speed, 0u32),
        "down" => ("DirectionDown", speed, 0),
        "left" => ("DirectionLeft", speed, 0),
        "right" => ("DirectionRight", speed, 0),
        "up_left" => ("DirectionLeftUp", speed, 0),
        "up_right" => ("DirectionRightUp", speed, 0),
        "down_left" => ("DirectionLeftDown", speed, 0),
        "down_right" => ("DirectionRightDown", speed, 0),
        "zoom_in" => ("ZoomTile", speed, 0),
        "zoom_out" => ("ZoomWide", speed, 0),
        "goto_preset" => ("GotoPreset", speed, parse_preset_num(&cmd.preset) as u32),
        "set_preset" => ("SetPreset", speed, parse_preset_num(&cmd.preset) as u32),
        "home" => ("GotoPreset", speed, 1),
        _ => ("DirectionUp", 0, 0), // stop uses Aux/Stop flag
    };

    let step_val = if effective == "stop" { 0 } else { step };
    let preset_val = if effective == "goto_preset" || effective == "set_preset" || effective == "home" {
        preset
    } else {
        0
    };
    let ptz_json = serde_json::json!({
        "Name": "OPPTZControl",
        "OPPTZControl": {
            "Command": dvrip_cmd,
            "Parameter": {
                "AUX": { "Number": 0, "Status": "Off" },
                "Channel": ch,
                "MenuOpts": "Enter",
                "POINT": { "bottom": 0, "left": 0, "right": 0, "top": 0 },
                "Pattern": "SetBegin",
                "Preset": preset_val,
                "Step": step_val,
                "Tour": 0
            }
        },
        "SessionID": format!("0x{:08x}", session_id)
    })
    .to_string();

    let ptz_pkt = build_dvrip_packet(session_id, 1, MSG_PTZ_REQ, &ptz_json);
    stream
        .write_all(&ptz_pkt)
        .map_err(|e| format!("DVRIP gửi PTZ lỗi: {e}"))?;
    let _ = read_dvrip_response(&mut stream);
    Ok(format!("DVRIP PTZ: {dvrip_cmd} (CH{})", ch + 1))
}
