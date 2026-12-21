//! Clean-room GPL-3.0-or-later native camera drivers & protocol auto-prober.
//!
//! Supported built-in native protocols (no ONVIF and no proprietary SDK binaries required):
//! - Hikvision ISAPI (Hikvision, HiLook, OEM Hik, EZVIZ LAN)
//! - Dahua HTTP CGI (Dahua, KBVision, IMOU LAN)
//! - Hi3510 / CamHi HTTP CGI (Danale / Zesic / J-Tech / ZOSI OEM)
//! - DVRIP / NETIP (TCP 34567 via go2rtc `dvrip://` for XMEye / iCSee / J-Tech / Zesic-XM OEM)
//! - Pure-Rust RTSP DESCRIBE Auto-Prober + Vendor Port Fingerprinting (37777, 8000, 34567, 2020, 554, 5544)
//! - External Out-of-Process JSON-RPC 2.0 Driver Plugins (for Tapo KLAP / user-supplied SDK wrappers)

pub mod ai_plugin;
pub mod dahua_cgi;
pub mod dahua_ts_switch;
pub mod digest;
pub mod dvrip;
pub mod external_plugin;
pub mod hi3510_cgi;
pub mod hikvision_isapi;
pub mod sd_playback;
pub mod snmp;
pub mod unv_lapi;

use crate::drivers::digest::{build_digest_header, parse_digest_challenge};
use crate::models::{AutoProbeResult, Camera, DetectedLens, PtzCommand};
use crate::onvif;
use base64::Engine;
use std::collections::HashSet;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::path::Path;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

/// Remembers camera IDs whose firmware disables HTTP CGI (e.g. IMOU Wi-Fi port 80)
/// so subsequent PTZ calls fall through to ONVIF immediately with zero delay.
static CGI_UNSUPPORTED_CACHE: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();

fn is_cgi_marked_unsupported(cam_id: &str) -> bool {
    CGI_UNSUPPORTED_CACHE
        .get_or_init(|| Mutex::new(HashSet::new()))
        .lock()
        .map(|s| s.contains(cam_id))
        .unwrap_or(false)
}

fn mark_cgi_unsupported(cam_id: &str) {
    if let Ok(mut s) = CGI_UNSUPPORTED_CACHE
        .get_or_init(|| Mutex::new(HashSet::new()))
        .lock()
    {
        s.insert(cam_id.to_string());
    }
}

fn encode_cred_part(s: &str) -> String {
    s.replace('%', "%25")
        .replace('@', "%40")
        .replace(':', "%3A")
        .replace('/', "%2F")
        .replace('#', "%23")
        .replace('?', "%3F")
        .replace(' ', "%20")
}

pub fn build_auth_prefix(user: &str, pass: &str) -> String {
    if user.trim().is_empty() {
        String::new()
    } else {
        format!("{}:{}@", encode_cred_part(user.trim()), encode_cred_part(pass))
    }
}

/// Pure-Rust TCP probe for Xiongmai / XMEye / iCSee / OEM DVRIP (NETIP) protocol on TCP 34567.
pub fn probe_dvrip_port(ip: &str, port: u16) -> bool {
    let target = format!("{ip}:{port}");
    let Ok(mut addrs) = target.to_socket_addrs() else {
        return false;
    };
    let Some(addr) = addrs.next() else {
        return false;
    };
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(450)) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(550)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(450)));

    let payload = br#"{"EncryptType":"MD5","LoginType":"DVRIP-Web","PassWord":"","UserName":"admin"}"#;
    let mut pkt = Vec::with_capacity(20 + payload.len());
    pkt.push(0xFF);
    pkt.push(0x00);
    pkt.extend_from_slice(&[0x00, 0x00]);
    pkt.extend_from_slice(&0u32.to_le_bytes());
    pkt.extend_from_slice(&0u32.to_le_bytes());
    pkt.push(0x00);
    pkt.push(0x00);
    pkt.extend_from_slice(&1000u16.to_le_bytes());
    pkt.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    pkt.extend_from_slice(payload);

    if stream.write_all(&pkt).is_err() {
        return false;
    }
    let mut buf = [0u8; 64];
    match stream.read(&mut buf) {
        Ok(n) if n >= 20 && buf[0] == 0xFF => true,
        _ => false,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RtspProbeOutcome {
    Ok,
    Unauthorized { realm: String },
    Failed,
}

/// Pure-Rust TCP RTSP `DESCRIBE` probe supporting Basic and RFC 2617 Digest Auth.
pub fn probe_rtsp_describe(
    ip: &str,
    port: u16,
    user: &str,
    pass: &str,
    path: &str,
) -> RtspProbeOutcome {
    let clean_path = if path.starts_with('/') {
        path.to_string()
    } else {
        format!("/{path}")
    };
    let url = format!("rtsp://{ip}:{port}{clean_path}");
    let addr_str = format!("{ip}:{port}");
    let addr = match addr_str.parse::<SocketAddr>() {
        Ok(a) => a,
        Err(_) => match addr_str.to_socket_addrs().ok().and_then(|mut it| it.next()) {
            Some(a) => a,
            None => return RtspProbeOutcome::Failed,
        },
    };
    probe_rtsp_addr(addr, &url, user, pass)
}

fn probe_rtsp_addr(addr: SocketAddr, url: &str, user: &str, pass: &str) -> RtspProbeOutcome {
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(450)) else {
        return RtspProbeOutcome::Failed;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(800)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(450)));

    let req1 = format!(
        "DESCRIBE {url} RTSP/1.0\r\nCSeq: 1\r\nUser-Agent: CCTV-Manager/2.0\r\nAccept: application/sdp\r\n\r\n"
    );
    if stream.write_all(req1.as_bytes()).is_err() {
        return RtspProbeOutcome::Failed;
    }
    let mut buf = [0u8; 2048];
    let n = match stream.read(&mut buf) {
        Ok(n) if n > 0 => n,
        _ => return RtspProbeOutcome::Failed,
    };
    let resp1 = String::from_utf8_lossy(&buf[..n]).to_string();
    let first_line = resp1.lines().next().unwrap_or("");
    if first_line.contains(" 200 ") {
        return RtspProbeOutcome::Ok;
    }
    if !first_line.contains(" 401 ") {
        return RtspProbeOutcome::Failed;
    }

    // Parse WWW-Authenticate header (prefer Digest if multiple headers exist)
    let mut digest_hdr = None;
    let mut basic_found = false;
    for line in resp1.lines() {
        let lower = line.to_lowercase();
        if lower.starts_with("www-authenticate:") {
            let val = line[17..].trim();
            if val.to_lowercase().starts_with("digest") {
                digest_hdr = Some(val.to_string());
            } else if val.to_lowercase().starts_with("basic") {
                basic_found = true;
            }
        }
    }

    let realm = digest_hdr
        .as_deref()
        .and_then(|h| parse_digest_challenge(h).get("realm").cloned())
        .unwrap_or_default();

    // If credentials are missing, immediately report 401 + detected realm
    if user.trim().is_empty() || pass.is_empty() {
        return RtspProbeOutcome::Unauthorized { realm };
    }

    let auth_header = if let Some(ch) = digest_hdr {
        build_digest_header("DESCRIBE", url, user.trim(), pass, &ch)
    } else if basic_found {
        let b64 = base64::engine::general_purpose::STANDARD
            .encode(format!("{}:{}", user.trim(), pass));
        format!("Basic {b64}")
    } else {
        return RtspProbeOutcome::Unauthorized { realm };
    };

    let req2 = format!(
        "DESCRIBE {url} RTSP/1.0\r\nCSeq: 2\r\nUser-Agent: CCTV-Manager/2.0\r\nAccept: application/sdp\r\nAuthorization: {auth_header}\r\n\r\n"
    );
    let send_and_check = |s: &mut TcpStream| -> Option<RtspProbeOutcome> {
        s.write_all(req2.as_bytes()).ok()?;
        let mut b2 = [0u8; 2048];
        let n2 = s.read(&mut b2).ok()?;
        if n2 == 0 {
            return None;
        }
        let r2 = String::from_utf8_lossy(&b2[..n2]);
        let l2 = r2.lines().next().unwrap_or("");
        if l2.contains(" 200 ") {
            Some(RtspProbeOutcome::Ok)
        } else if l2.contains(" 401 ") {
            Some(RtspProbeOutcome::Unauthorized {
                realm: realm.clone(),
            })
        } else {
            Some(RtspProbeOutcome::Failed)
        }
    };

    if let Some(res) = send_and_check(&mut stream) {
        return res;
    }
    if let Ok(mut s2) = TcpStream::connect_timeout(&addr, Duration::from_millis(450)) {
        let _ = s2.set_read_timeout(Some(Duration::from_millis(800)));
        return send_and_check(&mut s2).unwrap_or(RtspProbeOutcome::Failed);
    }
    RtspProbeOutcome::Failed
}

struct RtspCandidate {
    brand: &'static str,
    main_path: &'static str,
    sub_path: &'static str,
    control: &'static str,
}

fn candidate_list(brand_hint: &str) -> Vec<RtspCandidate> {
    let mut all = vec![
        RtspCandidate {
            brand: "Dahua / IMOU",
            main_path: "/cam/realmonitor?channel=1&subtype=0",
            sub_path: "/cam/realmonitor?channel=1&subtype=1",
            control: "auto",
        },
        RtspCandidate {
            brand: "Hikvision",
            main_path: "/Streaming/Channels/101",
            sub_path: "/Streaming/Channels/102",
            control: "hikvision_isapi",
        },
        RtspCandidate {
            brand: "Danale / Zesic",
            main_path: "/11",
            sub_path: "/12",
            control: "hi3510_cgi",
        },
        RtspCandidate {
            brand: "Danale / Zesic",
            main_path: "/live/ch00_0",
            sub_path: "/live/ch00_1",
            control: "hi3510_cgi",
        },
        RtspCandidate {
            brand: "Danale / ZOSI",
            main_path: "/ucast/11",
            sub_path: "/ucast/12",
            control: "hi3510_cgi",
        },
        RtspCandidate {
            brand: "Danale / OEM",
            main_path: "/ch0_0.264",
            sub_path: "/ch0_1.264",
            control: "hi3510_cgi",
        },
        RtspCandidate {
            brand: "EZVIZ",
            main_path: "/h264/ch1/main/av_stream",
            sub_path: "/h264/ch1/sub/av_stream",
            control: "hikvision_isapi",
        },
        RtspCandidate {
            brand: "Tapo",
            main_path: "/stream1",
            sub_path: "/stream2",
            control: "auto",
        },
        RtspCandidate {
            brand: "Danale / OEM",
            main_path: "/stream0",
            sub_path: "/stream1",
            control: "hi3510_cgi",
        },
        RtspCandidate {
            brand: "Uniview",
            main_path: "/unicast/c1/s0/live",
            sub_path: "/unicast/c1/s1/live",
            control: "onvif",
        },
    ];

    let hint = brand_hint.to_lowercase();
    if !hint.is_empty() {
        all.sort_by_key(|c| {
            let b = c.brand.to_lowercase();
            if b.contains(&hint)
                || (hint.contains("imou") && b.contains("dahua"))
                || (hint.contains("kbvision") && b.contains("dahua"))
                || (hint.contains("hilook") && b.contains("hikvision"))
                || ((hint.contains("danale")
                    || hint.contains("zesic")
                    || hint.contains("j-tech")
                    || hint.contains("zosi"))
                    && b.contains("danale"))
            {
                0
            } else {
                1
            }
        });
    }
    all
}

/// Builds channel-specific Main/Sub paths for multi-lens (2–4 lens) cameras from a channel-1 path template.
fn build_lens_paths(main_path_ch1: &str, sub_path_ch1: &str, ch: u16) -> (String, String) {
    if ch <= 1 {
        return (main_path_ch1.to_string(), sub_path_ch1.to_string());
    }
    let ch0 = ch.saturating_sub(1);
    let replace_ch = |p: &str, is_sub: bool| -> String {
        if p.contains("channel=1") {
            p.replace("channel=1", &format!("channel={ch}"))
        } else if p.contains("/Streaming/Channels/101") {
            p.replace("/Streaming/Channels/101", &format!("/Streaming/Channels/{ch}01"))
        } else if p.contains("/Streaming/Channels/102") {
            p.replace("/Streaming/Channels/102", &format!("/Streaming/Channels/{ch}02"))
        } else if p.contains("/h264/ch1/") {
            p.replace("/h264/ch1/", &format!("/h264/ch{ch}/"))
        } else if p.contains("/unicast/c1/") {
            p.replace("/unicast/c1/", &format!("/unicast/c{ch}/"))
        } else if p == "/11" {
            format!("/{ch}1")
        } else if p == "/12" {
            format!("/{ch}2")
        } else if p == "/ucast/11" {
            format!("/ucast/{ch}1")
        } else if p == "/ucast/12" {
            format!("/ucast/{ch}2")
        } else if p.contains("/live/ch00_") {
            p.replace("/live/ch00_", &format!("/live/ch{:02}_", ch0))
        } else if p.contains("/ch0_") {
            p.replace("/ch0_", &format!("/ch{ch0}_"))
        } else if p.starts_with("dvrip://") && p.contains("channel=0") {
            p.replace("channel=0", &format!("channel={ch0}"))
        } else if p == "/stream1" || p == "/stream2" {
            let idx = (ch - 1) * 2 + if is_sub { 2 } else { 1 };
            format!("/stream{idx}")
        } else {
            p.to_string()
        }
    };
    (replace_ch(main_path_ch1, false), replace_ch(sub_path_ch1, true))
}

/// Automatically probes native camera protocols (ISAPI, Dahua CGI, Hi3510 CGI, vendor TCP ports,
/// DVRIP 34567, multi-lens channels 1..4, and brand RTSP stream paths) WITHOUT requiring ONVIF.
pub async fn auto_probe_camera(
    ip: &str,
    rtsp_port: u16,
    http_port: u16,
    username: &str,
    password: &str,
    brand_hint: &str,
) -> AutoProbeResult {
    let ip_trim = ip.trim().to_string();
    let rtsp_p = if rtsp_port == 0 { 554 } else { rtsp_port };
    let http_p = if http_port == 0 { 80 } else { http_port };
    let user = username.trim().to_string();
    let pass = password.to_string();
    let auth = build_auth_prefix(&user, &pass);

    let mut notes = Vec::new();
    let mut detected_brand = brand_hint.trim().to_string();
    let mut detected_model = String::new();
    let mut detected_control = "auto".to_string();

    // 1. Run vendor port fingerprinting + native HTTP API probes in parallel (< 1s total)
    let ip_ports = ip_trim.clone();
    let ports_fut = tokio::task::spawn_blocking(move || {
        let p37777 = onvif::check_tcp_port(&ip_ports, 37777, 350); // Dahua / IMOU / KBVision native
        let p8000 = onvif::check_tcp_port(&ip_ports, 8000, 350);   // Hikvision / HiLook / EZVIZ
        let p2020 = onvif::check_tcp_port(&ip_ports, 2020, 350);   // TP-Link Tapo
        let dvrip = probe_dvrip_port(&ip_ports, 34567);            // XMEye / iCSee / OEM DVRIP
        (p37777, p8000, p2020, dvrip)
    });

    let (port_res, isapi_res, dahua_res, hi3510_res) = tokio::join!(
        ports_fut,
        hikvision_isapi::probe_isapi(&ip_trim, http_p, &user, &pass),
        dahua_cgi::probe_dahua_cgi(&ip_trim, http_p, &user, &pass),
        hi3510_cgi::probe_hi3510(&ip_trim, http_p, &user, &pass),
    );
    let (has_dahua_37777, has_hik_8000, has_tapo_2020, dvrip_supported) =
        port_res.unwrap_or((false, false, false, false));

    if let Some(info) = isapi_res {
        detected_control = "hikvision_isapi".to_string();
        if detected_brand.is_empty() || detected_brand.eq_ignore_ascii_case("onvif") {
            detected_brand = "Hikvision".to_string();
        }
        detected_model = if !info.model.is_empty() {
            info.model
        } else {
            info.device_name
        };
        notes.push(format!("Nhận diện gốc Hikvision ISAPI ({})", detected_model));
    } else if let Some(ref info) = dahua_res {
        detected_control = "dahua_cgi".to_string();
        if detected_brand.is_empty() || detected_brand.eq_ignore_ascii_case("onvif") {
            detected_brand = "Dahua".to_string();
        }
        detected_model = info.device_type.clone();
        notes.push(format!(
            "Nhận diện gốc Dahua/KBVision HTTP CGI ({})",
            detected_model
        ));
    } else if let Some(model) = hi3510_res {
        detected_control = "hi3510_cgi".to_string();
        if detected_brand.is_empty() || detected_brand.eq_ignore_ascii_case("onvif") {
            detected_brand = "Danale".to_string();
        }
        detected_model = model.clone();
        notes.push(format!("Nhận diện gốc Hi3510/Danale OEM CGI ({model})"));
    }

    if has_dahua_37777 {
        if detected_brand.is_empty() || detected_brand.eq_ignore_ascii_case("onvif") {
            detected_brand = "IMOU".to_string();
        }
        notes.push("Phát hiện cổng gốc Dahua/IMOU/KBVision (TCP 37777)".to_string());
    }
    if has_hik_8000 {
        if detected_brand.is_empty() || detected_brand.eq_ignore_ascii_case("onvif") {
            detected_brand = "Hikvision".to_string();
        }
        notes.push("Phát hiện cổng gốc Hikvision/HiLook (TCP 8000)".to_string());
    }
    if has_tapo_2020 {
        if detected_brand.is_empty() || detected_brand.eq_ignore_ascii_case("onvif") {
            detected_brand = "Tapo".to_string();
        }
        notes.push("Phát hiện cổng TP-Link Tapo (TCP 2020)".to_string());
    }
    if dvrip_supported {
        notes.push("Phát hiện cổng DVRIP/NETIP 34567 (hỗ trợ dvrip:// qua go2rtc)".to_string());
    }

    // 2. Pure-Rust RTSP DESCRIBE Auto-Prober (port 554 + fallback 5544 for Danale)
    let candidates = candidate_list(&detected_brand);
    let ip_rtsp = ip_trim.clone();
    let user_rtsp = user.clone();
    let pass_rtsp = pass.clone();

    enum RtspScanResult {
        Matched {
            port: u16,
            brand: String,
            main_path: String,
            sub_path: String,
            control: String,
        },
        NeedsAuth {
            port: u16,
            realm: String,
            brand: String,
            main_path: String,
            sub_path: String,
            control: String,
        },
        None,
    }

    let scan_res = tokio::task::spawn_blocking(move || {
        let ports = if rtsp_p == 554 {
            vec![554u16, 5544u16]
        } else {
            vec![rtsp_p, 554u16]
        };
        let mut first_unauth: Option<RtspScanResult> = None;

        for p in ports {
            if !onvif::check_tcp_port(&ip_rtsp, p, 450) {
                continue;
            }
            for c in &candidates {
                match probe_rtsp_describe(&ip_rtsp, p, &user_rtsp, &pass_rtsp, c.main_path) {
                    RtspProbeOutcome::Ok => {
                        let sub_ok = probe_rtsp_describe(
                            &ip_rtsp,
                            p,
                            &user_rtsp,
                            &pass_rtsp,
                            c.sub_path,
                        ) == RtspProbeOutcome::Ok;
                        return RtspScanResult::Matched {
                            port: p,
                            brand: c.brand.to_string(),
                            main_path: c.main_path.to_string(),
                            sub_path: if sub_ok {
                                c.sub_path.to_string()
                            } else {
                                c.main_path.to_string()
                            },
                            control: c.control.to_string(),
                        };
                    }
                    RtspProbeOutcome::Unauthorized { realm } => {
                        if first_unauth.is_none() {
                            first_unauth = Some(RtspScanResult::NeedsAuth {
                                port: p,
                                realm,
                                brand: c.brand.to_string(),
                                main_path: c.main_path.to_string(),
                                sub_path: c.sub_path.to_string(),
                                control: c.control.to_string(),
                            });
                        }
                        // If password is empty, no need to test all 10 paths—they will all return 401
                        if pass_rtsp.is_empty() {
                            if let Some(result) = first_unauth {
                                return result;
                            }
                        }
                    }
                    RtspProbeOutcome::Failed => {}
                }
            }
        }
        first_unauth.unwrap_or(RtspScanResult::None)
    })
    .await
    .unwrap_or(RtspScanResult::None);

    match scan_res {
        RtspScanResult::Matched {
            port: used_port,
            brand: rtsp_brand,
            main_path,
            sub_path,
            control: rtsp_ctrl,
        } => {
            if detected_brand.is_empty() || detected_brand.eq_ignore_ascii_case("onvif") {
                detected_brand = rtsp_brand;
            }
            if detected_control == "auto" {
                // On IMOU Wi-Fi (port 37777 open, HTTP CGI timed out), keep "auto" so PTZ uses ONVIF cleanly
                if has_dahua_37777 && dahua_res.is_none() {
                    detected_control = "auto".to_string();
                } else {
                    detected_control = rtsp_ctrl;
                }
            }
            let main_url = format!("rtsp://{auth}{ip_trim}:{used_port}{main_path}");
            let sub_url = format!("rtsp://{auth}{ip_trim}:{used_port}{sub_path}");

            // Probe additional lenses (CH2..CH4) for multi-lens cameras (IMOU Cruiser/Ranger Dual, EZVIZ H9c, Hikvision TandemVu, Dahua Dual, Danale Dual)
            let mut detected_lenses = vec![DetectedLens {
                channel: 1,
                label: "Mắt 1 (CH1)".to_string(),
                main_path: main_path.clone(),
                sub_path: sub_path.clone(),
            }];
            let ip_multi = ip_trim.clone();
            let user_multi = user.clone();
            let pass_multi = pass.clone();
            let mp1 = main_path.clone();
            let sp1 = sub_path.clone();
            let extra_lenses = tokio::task::spawn_blocking(move || {
                let mut extras = Vec::new();
                for ch in 2..=4u16 {
                    let (m_ch, s_ch) = build_lens_paths(&mp1, &sp1, ch);
                    if m_ch == mp1 {
                        break;
                    }
                    if probe_rtsp_describe(&ip_multi, used_port, &user_multi, &pass_multi, &m_ch)
                        == RtspProbeOutcome::Ok
                    {
                        let sub_ok =
                            probe_rtsp_describe(&ip_multi, used_port, &user_multi, &pass_multi, &s_ch)
                                == RtspProbeOutcome::Ok;
                        extras.push(DetectedLens {
                            channel: ch,
                            label: format!("Mắt {ch} (CH{ch})"),
                            main_path: m_ch.clone(),
                            sub_path: if sub_ok { s_ch } else { m_ch },
                        });
                    } else {
                        break;
                    }
                }
                extras
            })
            .await
            .unwrap_or_default();
            detected_lenses.extend(extra_lenses);

            if detected_lenses.len() > 1 {
                notes.push(format!(
                    "Phát hiện camera ĐA ỐNG KÍNH: {} mắt (CH1–CH{})",
                    detected_lenses.len(),
                    detected_lenses.len()
                ));
            }
            notes.push(format!(
                "RTSP DESCRIBE 200 OK cổng {used_port}: {main_path} (HD) & {sub_path} (SD)"
            ));
            return AutoProbeResult {
                ok: true,
                detected_protocol: detected_control,
                detected_brand,
                detected_model,
                main_url,
                sub_url,
                main_path,
                sub_path,
                rtsp_port: used_port,
                http_port: http_p,
                dvrip_supported,
                detected_lenses,
                message: notes.join(" · "),
            };
        }
        RtspScanResult::NeedsAuth {
            port: used_port,
            realm,
            brand: rtsp_brand,
            mut main_path,
            mut sub_path,
            control: rtsp_ctrl,
        } => {
            // Fingerprint Dahua/IMOU/KBVision directly from RTSP Digest realm ("Login to <ID>")
            if realm.to_lowercase().starts_with("login to ") || has_dahua_37777 {
                if detected_brand.is_empty() || detected_brand.eq_ignore_ascii_case("onvif") {
                    detected_brand = "IMOU".to_string();
                }
                main_path = "/cam/realmonitor?channel=1&subtype=0".to_string();
                sub_path = "/cam/realmonitor?channel=1&subtype=1".to_string();
                detected_control = if dahua_res.is_some() {
                    "dahua_cgi".to_string()
                } else {
                    "auto".to_string()
                };
            } else if detected_brand.is_empty() || detected_brand.eq_ignore_ascii_case("onvif") {
                detected_brand = rtsp_brand;
                if detected_control == "auto" {
                    detected_control = rtsp_ctrl;
                }
            }
            if !realm.is_empty() {
                notes.push(format!("RTSP {used_port} phản hồi 401 (Realm: {realm})"));
            } else {
                notes.push(format!("RTSP {used_port} mở và yêu cầu xác thực (401)"));
            }
            let auth_hint = if pass.is_empty() {
                "Vui lòng nhập Mật khẩu / Safety Code (in trên tem camera) rồi bấm Tự dò lại để xác nhận luồng!"
            } else {
                "Mật khẩu hoặc tài khoản bị từ chối (401 Unauthorized) — kiểm tra lại Safety Code / Password."
            };
            notes.push(auth_hint.to_string());
            return AutoProbeResult {
                ok: false,
                detected_protocol: detected_control,
                detected_brand,
                detected_model,
                main_url: String::new(),
                sub_url: String::new(),
                main_path,
                sub_path,
                rtsp_port: used_port,
                http_port: http_p,
                dvrip_supported,
                detected_lenses: Vec::new(),
                message: notes.join(" · "),
            };
        }
        RtspScanResult::None => {}
    }

    // 3. Fallback: If RTSP failed/disabled but DVRIP 34567 is open, use native `dvrip://`!
    if dvrip_supported {
        let main_url = format!("dvrip://{auth}{ip_trim}:34567?channel=0&subtype=0");
        let sub_url = format!("dvrip://{auth}{ip_trim}:34567?channel=0&subtype=1");
        if detected_brand.is_empty() || detected_brand.eq_ignore_ascii_case("onvif") {
            detected_brand = "XMEye".to_string();
        }
        return AutoProbeResult {
            ok: true,
            detected_protocol: "dvrip".to_string(),
            detected_brand,
            detected_model,
            main_url: main_url.clone(),
            sub_url: sub_url.clone(),
            main_path: main_url.clone(),
            sub_path: sub_url.clone(),
            rtsp_port: 34567,
            http_port: http_p,
            dvrip_supported: true,
            detected_lenses: vec![DetectedLens {
                channel: 1,
                label: "Mắt 1 (CH1)".to_string(),
                main_path: main_url.clone(),
                sub_path: sub_url.clone(),
            }],
            message: notes.join(" · "),
        };
    }

    AutoProbeResult {
        ok: false,
        detected_protocol: detected_control,
        detected_brand,
        detected_model,
        main_url: String::new(),
        sub_url: String::new(),
        main_path: String::new(),
        sub_path: String::new(),
        rtsp_port: rtsp_p,
        http_port: http_p,
        dvrip_supported: false,
        detected_lenses: Vec::new(),
        message: if notes.is_empty() {
            "Không dò thấy cổng RTSP/ISAPI/Dahua CGI/DVRIP. Kiểm tra lại IP, tài khoản, mật khẩu hoặc bật RTSP trên app camera.".to_string()
        } else {
            format!("{} — nhưng chưa xác thực được đường dẫn RTSP.", notes.join(" · "))
        },
    }
}

/// Dispatches PTZ command to the best native protocol (no ONVIF required) with automatic ONVIF fallback.
pub async fn dispatch_ptz(
    cam: &Camera,
    cmd: &PtzCommand,
    app_data_dir: &Path,
) -> Result<String, String> {
    let proto = cam.control_protocol.trim().to_lowercase();
    let brand = cam.brand.trim().to_lowercase();

    match proto.as_str() {
        "hikvision_isapi" => {
            if let Ok(msg) = hikvision_isapi::ptz_control(cam, cmd).await {
                return Ok(msg);
            }
            return onvif::send_onvif_ptz(cam, cmd).await;
        }
        "dahua_cgi" => {
            if !is_cgi_marked_unsupported(&cam.id) {
                if let Ok(msg) = dahua_cgi::ptz_control(cam, cmd).await {
                    return Ok(msg);
                }
                mark_cgi_unsupported(&cam.id);
            }
            return onvif::send_onvif_ptz(cam, cmd).await;
        }
        "hi3510_cgi" => {
            if !is_cgi_marked_unsupported(&cam.id) {
                if let Ok(msg) = hi3510_cgi::ptz_control(cam, cmd).await {
                    return Ok(msg);
                }
                mark_cgi_unsupported(&cam.id);
            }
            return onvif::send_onvif_ptz(cam, cmd).await;
        }
        "dvrip" => {
            let cam_c = cam.clone();
            let cmd_c = cmd.clone();
            if let Ok(Ok(msg)) =
                tokio::task::spawn_blocking(move || dvrip::ptz_control_sync(&cam_c, &cmd_c)).await
            {
                return Ok(msg);
            }
            return onvif::send_onvif_ptz(cam, cmd).await;
        }
        "onvif" => {
            return onvif::send_onvif_ptz(cam, cmd).await;
        }
        p if p.starts_with("plugin:") => {
            if let Some(drv) = external_plugin::find_plugin_for_camera(app_data_dir, cam) {
                let cam_c = cam.clone();
                let cmd_c = cmd.clone();
                return tokio::task::spawn_blocking(move || {
                    external_plugin::invoke_plugin_ptz(&drv, &cam_c, &cmd_c)
                })
                .await
                .map_err(|e| e.to_string())?;
            }
            return Err("Không tìm thấy External Driver Plugin tương ứng trong thư mục drivers/".to_string());
        }
        _ => {}
    }

    // Auto routing: native brand driver first (no ONVIF), cached fast fallback to ONVIF
    if !is_cgi_marked_unsupported(&cam.id) {
        if brand.contains("hikvision") || brand.contains("hilook") || brand.contains("ezviz") {
            if let Ok(msg) = hikvision_isapi::ptz_control(cam, cmd).await {
                return Ok(msg);
            }
            mark_cgi_unsupported(&cam.id);
        } else if brand.contains("dahua") || brand.contains("kbvision") || brand.contains("imou") {
            if let Ok(msg) = dahua_cgi::ptz_control(cam, cmd).await {
                return Ok(msg);
            }
            mark_cgi_unsupported(&cam.id);
        } else if brand.contains("danale")
            || brand.contains("zesic")
            || brand.contains("j-tech")
            || brand.contains("zosi")
            || brand.contains("hi3510")
            || brand.contains("camhi")
        {
            if let Ok(msg) = hi3510_cgi::ptz_control(cam, cmd).await {
                return Ok(msg);
            }
            mark_cgi_unsupported(&cam.id);
        } else if brand.contains("xmeye") || brand.contains("dvrip") || brand.contains("icsee") {
            let cam_c = cam.clone();
            let cmd_c = cmd.clone();
            if let Ok(Ok(msg)) =
                tokio::task::spawn_blocking(move || dvrip::ptz_control_sync(&cam_c, &cmd_c)).await
            {
                return Ok(msg);
            }
        }
    }

    // Try ONVIF SOAP before falling back to any optional external sidecar plugin
    // so cameras like IMOU/Dahua/Hikvision always get real PTZ even when an SD-only SDK bridge is installed.
    match onvif::send_onvif_ptz(cam, cmd).await {
        Ok(msg) => Ok(msg),
        Err(onvif_err) => {
            if let Some(drv) = external_plugin::find_plugin_for_camera(app_data_dir, cam) {
                let cam_c = cam.clone();
                let cmd_c = cmd.clone();
                if let Ok(Ok(msg)) = tokio::task::spawn_blocking(move || {
                    external_plugin::invoke_plugin_ptz(&drv, &cam_c, &cmd_c)
                })
                .await
                {
                    return Ok(msg);
                }
            }
            Err(onvif_err)
        }
    }
}

/// Attempts fast native HTTP JPEG snapshot (ISAPI / Dahua CGI / Hi3510 CGI) before RTSP/FFmpeg decode.
pub async fn try_native_snapshot(cam: &Camera) -> Option<Vec<u8>> {
    if is_cgi_marked_unsupported(&cam.id) {
        return None;
    }
    let proto = cam.control_protocol.trim().to_lowercase();
    let brand = cam.brand.trim().to_lowercase();

    if proto == "hikvision_isapi" || brand.contains("hikvision") || brand.contains("hilook") {
        if let Ok(bytes) = hikvision_isapi::capture_snapshot(cam).await {
            return Some(bytes);
        }
    }
    if proto == "dahua_cgi"
        || brand.contains("dahua")
        || brand.contains("kbvision")
        || brand.contains("imou")
    {
        if let Ok(bytes) = dahua_cgi::capture_snapshot(cam).await {
            return Some(bytes);
        }
    }
    if proto == "hi3510_cgi"
        || brand.contains("danale")
        || brand.contains("zesic")
        || brand.contains("j-tech")
        || brand.contains("zosi")
        || brand.contains("hi3510")
    {
        if let Ok(bytes) = hi3510_cgi::capture_snapshot(cam).await {
            return Some(bytes);
        }
    }
    None
}

/// Auto-discovers NVR channels (name + optional real RTSP URI) via Hikvision ISAPI, Dahua CGI, or ONVIF GetProfiles/GetStreamUri.
pub async fn discover_nvr_channels(
    brand: &str,
    host: &str,
    http_port: u16,
    username: &str,
    password: &str,
    max_channels: u16,
) -> Vec<(u16, String, Option<String>)> {
    let b = brand.to_lowercase();
    if b.contains("hikvision") || b.contains("hilook") {
        let chs = hikvision_isapi::list_nvr_channels(host, http_port, username, password).await;
        if !chs.is_empty() {
            return chs.into_iter().map(|(c, n)| (c, n, None)).collect();
        }
    }
    if b.contains("dahua") || b.contains("kbvision") || b.contains("imou") {
        let chs = dahua_cgi::list_nvr_channels(host, http_port, username, password).await;
        if !chs.is_empty() {
            return chs.into_iter().map(|(c, n)| (c, n, None)).collect();
        }
    }
    let onvif_chs = onvif::discover_onvif_nvr_channels(
        host,
        http_port,
        username,
        password,
        max_channels.min(64) as usize,
    )
    .await;
    if !onvif_chs.is_empty() {
        return onvif_chs
            .into_iter()
            .map(|(c, n, uri)| (c, n, Some(uri)))
            .collect();
    }
    Vec::new()
}
