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

const MSG_CONFIG_SET: u16 = 1040;
const MSG_CONFIG_GET: u16 = 1042;
const MSG_SYSINFO_REQ: u16 = 1020;

fn dvrip_login_sync(
    host: &str,
    port: u16,
    username: &str,
    password: &str,
) -> Result<(TcpStream, u32), String> {
    let p = if port == 0 || port == 554 { 34567 } else { port };
    let target = format!("{}:{p}", host.trim());
    let addr = target
        .to_socket_addrs()
        .map_err(|e| format!("DVRIP địa chỉ lỗi: {e}"))?
        .next()
        .ok_or_else(|| "Không phân giải được địa chỉ DVRIP".to_string())?;
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(1500))
        .map_err(|e| format!("DVRIP không kết nối được cổng {p}: {e}"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_millis(2500)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(1500)));

    let user = if username.trim().is_empty() { "admin" } else { username.trim() };
    let login_json = serde_json::json!({
        "EncryptType": "MD5",
        "LoginType": "DVRIP-Web",
        "PassWord": sofia_hash(password),
        "UserName": user
    })
    .to_string();
    stream
        .write_all(&build_dvrip_packet(0, 0, MSG_LOGIN_REQ2, &login_json))
        .map_err(|e| format!("DVRIP gửi login lỗi: {e}"))?;
    let (session_id, login_val) = read_dvrip_response(&mut stream)?;
    let ret = login_val["Ret"].as_i64().unwrap_or(0);
    if ret != 100 && session_id == 0 {
        return Err(format!("DVRIP đăng nhập thất bại (Ret={ret})"));
    }
    Ok((stream, session_id))
}

/// Reads a named DVRIP JSON config section (e.g. `SystemInfo`, `StorageInfo`, `NetWork.NetNTP`, `ChannelTitle`).
pub fn get_config_sync(
    host: &str,
    port: u16,
    username: &str,
    password: &str,
    config_name: &str,
) -> Result<serde_json::Value, String> {
    let (mut stream, session_id) = dvrip_login_sync(host, port, username, password)?;
    let msg_id = if config_name == "SystemInfo" { MSG_SYSINFO_REQ } else { MSG_CONFIG_GET };
    let req = serde_json::json!({
        "Name": config_name,
        "SessionID": format!("0x{:08x}", session_id)
    })
    .to_string();
    stream
        .write_all(&build_dvrip_packet(session_id, 1, msg_id, &req))
        .map_err(|e| format!("DVRIP gửi getConfig lỗi: {e}"))?;
    let (_, val) = read_dvrip_response(&mut stream)?;
    Ok(val)
}

/// Configures Internet NTP sync on legacy XMeye / Xiongmai DVR/XVR over TCP 34567 (no IE ActiveX needed).
pub fn set_ntp_sync(
    host: &str,
    port: u16,
    username: &str,
    password: &str,
    ntp_host: &str,
    ntp_port: u16,
    interval_min: u32,
    timezone_idx: i32,
) -> Result<String, String> {
    let (mut stream, session_id) = dvrip_login_sync(host, port, username, password)?;
    let srv = if ntp_host.trim().is_empty() { "vn.pool.ntp.org" } else { ntp_host.trim() };
    let p = if ntp_port == 0 { 123 } else { ntp_port };
    let req = serde_json::json!({
        "Name": "NetWork.NetNTP",
        "NetWork.NetNTP": {
            "Enable": true,
            "Server": {
                "Address": "0x00000000",
                "Anonymity": false,
                "Name": srv,
                "Port": p
            },
            "TimeZone": timezone_idx,
            "UpdatePeriod": interval_min.clamp(5, 10080)
        },
        "SessionID": format!("0x{:08x}", session_id)
    })
    .to_string();
    stream
        .write_all(&build_dvrip_packet(session_id, 1, MSG_CONFIG_SET, &req))
        .map_err(|e| format!("DVRIP gửi NetNTP lỗi: {e}"))?;
    let (_, val) = read_dvrip_response(&mut stream)?;
    let ret = val["Ret"].as_i64().unwrap_or(0);
    if ret == 100 {
        Ok(format!("Đã bật NTP tự động ({srv}:{p}) qua DVRIP TCP 34567"))
    } else {
        Err(format!("DVRIP từ chối cấu hình NetNTP (Ret={ret})"))
    }
}

/// Queries current clock time on XMeye / Xiongmai DVR via `OPTimeQuery` (msg 1452).
pub fn get_time_sync(
    host: &str,
    port: u16,
    username: &str,
    password: &str,
) -> Result<serde_json::Value, String> {
    let (mut stream, session_id) = dvrip_login_sync(host, port, username, password)?;
    let req = serde_json::json!({
        "Name": "OPTimeQuery",
        "SessionID": format!("0x{:08x}", session_id)
    })
    .to_string();
    stream
        .write_all(&build_dvrip_packet(session_id, 1, 1452, &req))
        .map_err(|e| format!("DVRIP gửi OPTimeQuery lỗi: {e}"))?;
    let (_, val) = read_dvrip_response(&mut stream)?;
    Ok(val)
}

/// Silences alarm buzzer on XMeye / Xiongmai DVR via `OPAlarmOut`.
pub fn mute_buzzer_sync(
    host: &str,
    port: u16,
    username: &str,
    password: &str,
) -> Result<String, String> {
    let (mut stream, session_id) = dvrip_login_sync(host, port, username, password)?;
    let req = serde_json::json!({
        "Name": "OPAlarmOut",
        "OPAlarmOut": { "AlarmOutStatus": "CLOSE", "Channel": 0 },
        "SessionID": format!("0x{:08x}", session_id)
    })
    .to_string();
    stream
        .write_all(&build_dvrip_packet(session_id, 1, 1400, &req))
        .map_err(|e| format!("DVRIP gửi OPAlarmOut lỗi: {e}"))?;
    let (_, val) = read_dvrip_response(&mut stream)?;
    let ret = val["Ret"].as_i64().unwrap_or(0);
    if ret == 100 || ret == 0 {
        Ok(format!("Đã gửi lệnh tắt còi / đóng ngõ báo động qua DVRIP ({host})"))
    } else {
        Err(format!("DVRIP từ chối tắt còi (Ret={ret})"))
    }
}

/// Reads recent log entries from XMeye / Xiongmai DVR via `OPLogQuery` (msg 1442).
pub fn get_system_logs_sync(
    host: &str,
    port: u16,
    username: &str,
    password: &str,
) -> Result<serde_json::Value, String> {
    let (mut stream, session_id) = dvrip_login_sync(host, port, username, password)?;
    let now = chrono::Local::now();
    let start = (now - chrono::Duration::days(7)).format("%Y-%m-%d %H:%M:%S").to_string();
    let end = now.format("%Y-%m-%d %H:%M:%S").to_string();
    let req = serde_json::json!({
        "Name": "OPLogQuery",
        "OPLogQuery": {
            "BeginTime": start,
            "EndTime": end,
            "LogPosition": 0,
            "Type": "LogAll"
        },
        "SessionID": format!("0x{:08x}", session_id)
    })
    .to_string();
    stream
        .write_all(&build_dvrip_packet(session_id, 1, 1442, &req))
        .map_err(|e| format!("DVRIP gửi OPLogQuery lỗi: {e}"))?;
    let (_, val) = read_dvrip_response(&mut stream)?;
    Ok(val)
}

/// Reads `Simplify.Encode` configuration on XMeye / Xiongmai DVR.
pub fn get_encode_sync(
    host: &str,
    port: u16,
    username: &str,
    password: &str,
) -> Result<serde_json::Value, String> {
    get_config_sync(host, port, username, password, "Simplify.Encode")
}

