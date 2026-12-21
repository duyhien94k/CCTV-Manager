use crate::models::{Camera, DiscoveredDevice, PtzCommand};
use base64::Engine;
use chrono::Utc;
use std::collections::HashMap;
use std::net::{SocketAddr, TcpStream, UdpSocket};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Cache of camera_id -> (ptz_service_url, profile_token)
static PTZ_CACHE: OnceLock<Mutex<HashMap<String, (String, String)>>> = OnceLock::new();

pub fn discover_onvif_devices(
    existing_ips: &[String],
    bind_ip: Option<&str>,
) -> Result<Vec<DiscoveredDevice>, String> {
    let probe_uuid = uuid::Uuid::new_v4();
    let probe_msg = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<e:Envelope xmlns:e="http://www.w3.org/2003/05/soap-envelope"
            xmlns:w="http://schemas.xmlsoap.org/ws/2004/08/addressing"
            xmlns:d="http://schemas.xmlsoap.org/ws/2005/04/discovery"
            xmlns:dn="http://www.onvif.org/ver10/network/wsdl">
  <e:Header>
    <w:MessageID>uuid:{probe_uuid}</w:MessageID>
    <w:To e:mustUnderstand="true">urn:schemas-xmlsoap-org:ws:2005:04:discovery</w:To>
    <w:Action a:mustUnderstand="true" xmlns:a="http://schemas.xmlsoap.org/ws/2004/08/addressing">http://schemas.xmlsoap.org/ws/2005/04/discovery/Probe</w:Action>
  </e:Header>
  <e:Body>
    <d:Probe>
      <d:Types>dn:NetworkVideoTransmitter</d:Types>
    </d:Probe>
  </e:Body>
</e:Envelope>"#
    );

    let explicit_ip = bind_ip
        .map(|s| s.trim())
        .filter(|s| !s.is_empty() && *s != "all");

    let mut bind_addrs: Vec<String> = Vec::new();
    if let Some(ip) = explicit_ip {
        bind_addrs.push(format!("{ip}:0"));
    } else {
        // Multi-NIC discovery: bind every active IPv4 adapter so multicast reaches all LANs
        for nic in crate::integrations::list_windows_nics() {
            if !nic.ip.trim().is_empty() && !nic.ip.starts_with("127.") {
                let addr = format!("{}:0", nic.ip.trim());
                if !bind_addrs.contains(&addr) {
                    bind_addrs.push(addr);
                }
            }
        }
        if bind_addrs.is_empty() {
            bind_addrs.push("0.0.0.0:0".to_string());
        }
    }

    let mut sockets: Vec<UdpSocket> = Vec::new();
    for addr in &bind_addrs {
        if let Ok(sock) = UdpSocket::bind(addr) {
            let _ = sock.set_read_timeout(Some(Duration::from_millis(90)));
            let _ = sock.set_broadcast(true);
            sockets.push(sock);
        }
    }
    if sockets.is_empty() {
        let sock = UdpSocket::bind("0.0.0.0:0").map_err(|e| format!("UDP bind failed: {e}"))?;
        let _ = sock.set_read_timeout(Some(Duration::from_millis(120)));
        let _ = sock.set_broadcast(true);
        sockets.push(sock);
    }

    // 1. ONVIF WS-Discovery (UDP 3702)
    let onvif_mcast: SocketAddr = SocketAddr::from(([239, 255, 255, 250], 3702));
    // 2. Hikvision SADP Probe (UDP 37020)
    let sadp_uuid = uuid::Uuid::new_v4();
    let sadp_msg = format!(
        r#"<?xml version="1.0" encoding="utf-8"?><Probe><Uuid>{sadp_uuid}</Uuid><Types>inquiry</Types></Probe>"#
    );
    let sadp_mcast: SocketAddr = SocketAddr::from(([239, 255, 255, 250], 37020));
    // 3. Dahua / IMOU DHIP JSON Discovery (UDP 37810)
    let dhip_json = br#"{"method":"DHDiscover.search","params":{"mac":"","uni":1}}"#;
    let mut dhip_pkt = Vec::with_capacity(32 + dhip_json.len());
    dhip_pkt.extend_from_slice(&[0x20, 0x00, 0x00, 0x00, 0x44, 0x48, 0x49, 0x50]);
    dhip_pkt.extend_from_slice(&[0u8; 8]);
    let len_le = (dhip_json.len() as u32).to_le_bytes();
    dhip_pkt.extend_from_slice(&len_le);
    dhip_pkt.extend_from_slice(&[0u8; 4]);
    dhip_pkt.extend_from_slice(&len_le);
    dhip_pkt.extend_from_slice(&[0u8; 4]);
    dhip_pkt.extend_from_slice(dhip_json);
    let dhip_mcast: SocketAddr = SocketAddr::from(([239, 255, 255, 250], 37810));

    for sock in &sockets {
        let _ = sock.send_to(probe_msg.as_bytes(), onvif_mcast);
        let _ = sock.send_to(sadp_msg.as_bytes(), sadp_mcast);
        let _ = sock.send_to(&dhip_pkt, dhip_mcast);
    }

    std::thread::sleep(Duration::from_millis(120));
    for sock in &sockets {
        let _ = sock.send_to(probe_msg.as_bytes(), onvif_mcast);
        let _ = sock.send_to(&dhip_pkt, dhip_mcast);
    }

    let mut found: HashMap<String, DiscoveredDevice> = HashMap::new();
    let mut buf = [0u8; 8192];
    let deadline = Instant::now() + Duration::from_millis(2500);

    while Instant::now() < deadline {
        for socket in &sockets {
            if Instant::now() >= deadline {
                break;
            }
            match socket.recv_from(&mut buf) {
            Ok((len, src)) => {
                let ip = src.ip().to_string();
                let raw = String::from_utf8_lossy(&buf[..len]).to_string();
                let already_saved = existing_ips.iter().any(|e| e == &ip);

                // Parse Dahua/IMOU DHIP JSON response (starts with DHIP header + JSON)
                if let Some(json_start) = raw.find('{') {
                    if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw[json_start..]) {
                        let dev = &val["params"]["deviceInfo"];
                        if dev.is_object() {
                            let model = dev["DeviceType"]
                                .as_str()
                                .or_else(|| dev["MachineName"].as_str())
                                .unwrap_or("Dahua/IMOU")
                                .to_string();
                            let serial = dev["SerialNo"]
                                .as_str()
                                .unwrap_or("Không có serial")
                                .to_string();
                            let mac = val["params"]["mac"]
                                .as_str()
                                .unwrap_or("")
                                .to_uppercase();
                            let vendor = dev["Vendor"].as_str().unwrap_or("").to_lowercase();
                            let brand = if model.to_uppercase().starts_with("IPC-S")
                                || model.to_uppercase().starts_with("IPC-A")
                                || model.to_uppercase().starts_with("IPC-F")
                                || vendor.contains("imou")
                            {
                                "IMOU"
                            } else {
                                "Dahua"
                            };
                            let rtsp_port = dev["RtspPort"].as_u64().unwrap_or(554) as u16;
                            let http_port = dev["HttpPort"].as_u64().unwrap_or(80) as u16;
                            found.insert(
                                ip.clone(),
                                DiscoveredDevice {
                                    ip,
                                    onvif_port: http_port,
                                    rtsp_port,
                                    brand: brand.to_string(),
                                    model,
                                    serial,
                                    mac,
                                    xaddr: String::new(),
                                    already_saved,
                                },
                            );
                            continue;
                        }
                    }
                }

                // Parse Hikvision SADP XML response
                if raw.contains("<ProbeMatch>") && raw.contains("<DeviceSN>") {
                    let model = extract_tag(&raw, "DeviceDescription").unwrap_or_else(|| "Hikvision".to_string());
                    let serial = extract_tag(&raw, "DeviceSN").unwrap_or_else(|| "Không có serial".to_string());
                    let mac = extract_tag(&raw, "MAC").unwrap_or_default();
                    let http_port = extract_tag(&raw, "HttpPort")
                        .and_then(|s| s.parse::<u16>().ok())
                        .unwrap_or(80);
                    found.entry(ip.clone()).or_insert(DiscoveredDevice {
                        ip,
                        onvif_port: http_port,
                        rtsp_port: 554,
                        brand: "Hikvision".to_string(),
                        model,
                        serial,
                        mac,
                        xaddr: String::new(),
                        already_saved,
                    });
                    continue;
                }

                // Standard ONVIF WS-Discovery XML response
                let xaddr = extract_tag(&raw, "XAddrs").unwrap_or_default();
                let scopes = extract_tag(&raw, "Scopes").unwrap_or_default();
                let onvif_port = parse_port_from_xaddr(&xaddr).unwrap_or(80);
                let (brand, model) = guess_brand_and_model(&scopes, &raw);
                let mac = extract_scope_value(&scopes, "mac")
                    .or_else(|| extract_scope_value(&scopes, "MAC"))
                    .unwrap_or_default();
                let serial = extract_scope_value(&scopes, "serial")
                    .or_else(|| extract_scope_value(&scopes, "SN"))
                    .unwrap_or_else(|| "Không có serial".to_string());

                let rtsp_port = if check_tcp_port(&ip, 554, 250) { 554 } else { 554 };

                found.entry(ip.clone()).or_insert(DiscoveredDevice {
                    ip,
                    onvif_port,
                    rtsp_port,
                    brand,
                    model,
                    serial,
                    mac,
                    xaddr,
                    already_saved,
                });
            }
            Err(_) => continue,
        }
        }
    }

    let mut result: Vec<DiscoveredDevice> = found.into_values().collect();
    result.sort_by(|a, b| a.ip.cmp(&b.ip));
    Ok(result)
}

pub fn check_tcp_port(host: &str, port: u16, timeout_ms: u64) -> bool {
    let target = format!("{host}:{port}");
    use std::net::ToSocketAddrs;
    if let Ok(mut addrs) = target.to_socket_addrs() {
        if let Some(addr) = addrs.next() {
            return TcpStream::connect_timeout(&addr, Duration::from_millis(timeout_ms)).is_ok();
        }
    }
    false
}

pub async fn send_onvif_ptz(cam: &Camera, cmd: &PtzCommand) -> Result<String, String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(4))
        .build()
        .map_err(|e| e.to_string())?;

    let (ptz_url, profile_token) = resolve_ptz_target(&client, cam).await;

    let body = match cmd.action.as_str() {
        "stop" => format!(
            r#"<tptz:Stop xmlns:tptz="http://www.onvif.org/ver20/ptz/wsdl"><tptz:ProfileToken>{profile_token}</tptz:ProfileToken><tptz:PanTilt>true</tptz:PanTilt><tptz:Zoom>true</tptz:Zoom></tptz:Stop>"#
        ),
        "home" => format!(
            r#"<tptz:GotoHomePosition xmlns:tptz="http://www.onvif.org/ver20/ptz/wsdl"><tptz:ProfileToken>{profile_token}</tptz:ProfileToken></tptz:GotoHomePosition>"#
        ),
        "goto_preset" => {
            let p = cmd.preset.clone().unwrap_or_else(|| "1".to_string());
            format!(
                r#"<tptz:GotoPreset xmlns:tptz="http://www.onvif.org/ver20/ptz/wsdl"><tptz:ProfileToken>{profile_token}</tptz:ProfileToken><tptz:PresetToken>{p}</tptz:PresetToken></tptz:GotoPreset>"#
            )
        }
        "set_preset" => {
            let p = cmd.preset.clone().unwrap_or_else(|| "1".to_string());
            format!(
                r#"<tptz:SetPreset xmlns:tptz="http://www.onvif.org/ver20/ptz/wsdl"><tptz:ProfileToken>{profile_token}</tptz:ProfileToken><tptz:PresetName>Preset_{p}</tptz:PresetName><tptz:PresetToken>{p}</tptz:PresetToken></tptz:SetPreset>"#
            )
        }
        _ => {
            let x = (cmd.pan * cmd.speed).clamp(-1.0, 1.0);
            let y = (cmd.tilt * cmd.speed).clamp(-1.0, 1.0);
            let z = (cmd.zoom * cmd.speed).clamp(-1.0, 1.0);
            let mut vel = String::new();
            if x.abs() > 0.001 || y.abs() > 0.001 {
                vel.push_str(&format!(r#"<tt:PanTilt x="{x:.2}" y="{y:.2}"/>"#));
            }
            if z.abs() > 0.001 {
                vel.push_str(&format!(r#"<tt:Zoom x="{z:.2}"/>"#));
            }
            if vel.is_empty() {
                vel.push_str(r#"<tt:PanTilt x="0.00" y="0.00"/>"#);
            }
            format!(
                r#"<tptz:ContinuousMove xmlns:tptz="http://www.onvif.org/ver20/ptz/wsdl" xmlns:tt="http://www.onvif.org/ver10/schema"><tptz:ProfileToken>{profile_token}</tptz:ProfileToken><tptz:Velocity>{vel}</tptz:Velocity></tptz:ContinuousMove>"#
            )
        }
    };

    let soap = build_wsse_soap(&cam.username, &cam.password, &body);
    let resp = client
        .post(&ptz_url)
        .header("Content-Type", "application/soap+xml; charset=utf-8")
        .body(soap)
        .send()
        .await
        .map_err(|e| format!("PTZ ONVIF lỗi kết nối ({ptz_url}): {e}"))?;

    let status = resp.status();
    if status.is_success() {
        Ok(format!("PTZ {} OK ({profile_token})", cmd.action))
    } else {
        let err_txt = resp.text().await.unwrap_or_default();
        // Clear cached token on failure so next command re-discovers
        if let Some(cache) = PTZ_CACHE.get() {
            let _ = cache.lock().map(|mut m| m.remove(&cam.id));
        }
        let reason = extract_tag(&err_txt, "Text")
            .or_else(|| extract_tag(&err_txt, "faultstring"))
            .unwrap_or_else(|| format!("HTTP {}", status.as_u16()));
        Err(format!("PTZ {} từ chối: {reason}", cmd.action))
    }
}

async fn resolve_ptz_target(client: &reqwest::Client, cam: &Camera) -> (String, String) {
    let cache = PTZ_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock() {
        if let Some(cached) = guard.get(&cam.id) {
            return cached.clone();
        }
    }

    let device_url = format!("http://{}:{}/onvif/device_service", cam.ip, cam.onvif_port);
    let mut ptz_url = format!("http://{}:{}/onvif/ptz_service", cam.ip, cam.onvif_port);
    let mut media_url = format!("http://{}:{}/onvif/media_service", cam.ip, cam.onvif_port);

    // 1. Query GetCapabilities to find real Media & PTZ XAddrs
    let cap_soap = build_wsse_soap(
        &cam.username,
        &cam.password,
        r#"<GetCapabilities xmlns="http://www.onvif.org/ver10/device/wsdl"><Category>All</Category></GetCapabilities>"#,
    );
    if let Ok(r) = client
        .post(&device_url)
        .header("Content-Type", "application/soap+xml; charset=utf-8")
        .body(cap_soap)
        .send()
        .await
    {
        if let Ok(xml) = r.text().await {
            if let Some(ptz_sec) = extract_tag(&xml, "PTZ") {
                if let Some(x) = extract_tag(&ptz_sec, "XAddr") {
                    if x.starts_with("http") {
                        ptz_url = x;
                    }
                }
            }
            if let Some(media_sec) = extract_tag(&xml, "Media") {
                if let Some(x) = extract_tag(&media_sec, "XAddr") {
                    if x.starts_with("http") {
                        media_url = x;
                    }
                }
            }
        }
    }

    // 2. Query GetProfiles to find the real ProfileToken (e.g. Profile000 on IMOU/Dahua, Profile_1 on Hikvision)
    let mut profile_token = match cam.brand.to_lowercase().as_str() {
        "imou" | "dahua" | "kbvision" => "Profile000".to_string(),
        _ => "Profile_1".to_string(),
    };

    let prof_soap = build_wsse_soap(
        &cam.username,
        &cam.password,
        r#"<GetProfiles xmlns="http://www.onvif.org/ver10/media/wsdl"/>"#,
    );
    if let Ok(r) = client
        .post(&media_url)
        .header("Content-Type", "application/soap+xml; charset=utf-8")
        .body(prof_soap)
        .send()
        .await
    {
        if let Ok(xml) = r.text().await {
            if let Some(tok) = extract_best_ptz_profile_token(&xml, cam.channel) {
                profile_token = tok;
            }
        }
    }

    if let Ok(mut guard) = cache.lock() {
        guard.insert(cam.id.clone(), (ptz_url.clone(), profile_token.clone()));
    }
    (ptz_url, profile_token)
}

/// Selects the best ONVIF ProfileToken for PTZ on both single-lens and multi-lens (2–3 lens) cameras.
/// Prefers the profile matching `channel` that has `<PTZConfiguration>`, or falls back to the first PTZ-capable profile.
fn extract_best_ptz_profile_token(xml: &str, channel: u16) -> Option<String> {
    let mut profiles: Vec<(String, bool)> = Vec::new();
    let lower = xml.to_lowercase();
    let mut pos = 0;

    while let Some(idx) = lower[pos..].find("profiles ") {
        let abs = pos + idx;
        let rest = &xml[abs..];
        let lower_rest = &lower[abs..];
        let block_end = lower_rest
            .find("</trt:profiles>")
            .or_else(|| lower_rest.find("</profiles>"))
            .map(|e| e + 15)
            .unwrap_or(rest.len());
        let block = &rest[..block_end.min(rest.len())];

        if let Some(tok_idx) = block.find("token=\"") {
            let after = &block[tok_idx + 7..];
            if let Some(end) = after.find('"') {
                let candidate = after[..end].trim();
                if !candidate.is_empty() && !profiles.iter().any(|(t, _)| t == candidate) {
                    let has_ptz = block.to_lowercase().contains("ptzconfiguration");
                    profiles.push((candidate.to_string(), has_ptz));
                }
            }
        }
        pos = abs + 9;
    }

    if profiles.is_empty() {
        return None;
    }
    let ch_idx = channel.saturating_sub(1) as usize;
    // 1. If the exact channel profile exists and supports PTZ, use it
    if let Some((tok, true)) = profiles.get(ch_idx) {
        return Some(tok.clone());
    }
    // 2. On multi-lens cameras (e.g. IMOU Cruiser Dual / Hikvision TandemVu), Lens 1 is fixed and Lens 2/3 has PTZ
    if let Some((tok, true)) = profiles.iter().find(|(_, has_ptz)| *has_ptz) {
        return Some(tok.clone());
    }
    // 3. Fallback to channel index or first profile
    profiles
        .get(ch_idx)
        .or_else(|| profiles.first())
        .map(|(t, _)| t.clone())
}

fn build_wsse_soap(username: &str, password: &str, body_xml: &str) -> String {
    let nonce_bytes = uuid::Uuid::new_v4().into_bytes();
    let created = Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string();

    let mut raw = Vec::with_capacity(16 + created.len() + password.len());
    raw.extend_from_slice(&nonce_bytes);
    raw.extend_from_slice(created.as_bytes());
    raw.extend_from_slice(password.as_bytes());

    let digest_bytes = sha1_digest(&raw);
    let digest_b64 = base64::engine::general_purpose::STANDARD.encode(digest_bytes);
    let nonce_b64 = base64::engine::general_purpose::STANDARD.encode(nonce_bytes);
    let user_xml = xml_escape(username);

    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<s:Envelope xmlns:s="http://www.w3.org/2003/05/soap-envelope">
  <s:Header>
    <Security s:mustUnderstand="1" xmlns="http://docs.oasis-open.org/wss/2004/01/oasis-200401-wss-wssecurity-secext-1.0.xsd" xmlns:wsu="http://docs.oasis-open.org/wss/2004/01/oasis-200401-wss-wssecurity-utility-1.0.xsd">
      <UsernameToken>
        <Username>{user_xml}</Username>
        <Password Type="http://docs.oasis-open.org/wss/2004/01/oasis-200401-wss-username-token-profile-1.0#PasswordDigest">{digest_b64}</Password>
        <Nonce EncodingType="http://docs.oasis-open.org/wss/2004/01/oasis-200401-wss-soap-message-security-1.0#Base64Binary">{nonce_b64}</Nonce>
        <wsu:Created>{created}</wsu:Created>
      </UsernameToken>
    </Security>
  </s:Header>
  <s:Body>{body_xml}</s:Body>
</s:Envelope>"#
    )
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// Pure-Rust RFC 3174 SHA-1 for ONVIF WS-Security PasswordDigest
fn sha1_digest(data: &[u8]) -> [u8; 20] {
    let mut h0: u32 = 0x67452301;
    let mut h1: u32 = 0xEFCDAB89;
    let mut h2: u32 = 0x98BADCFE;
    let mut h3: u32 = 0x10325476;
    let mut h4: u32 = 0xC3D2E1F0;

    let bit_len = (data.len() as u64) * 8;
    let mut msg = data.to_vec();
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }

        let (mut a, mut b, mut c, mut d, mut e) = (h0, h1, h2, h3, h4);
        for i in 0..80 {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5A827999u32),
                20..=39 => (b ^ c ^ d, 0x6ED9EBA1u32),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1BBCDCu32),
                _ => (b ^ c ^ d, 0xCA62C1D6u32),
            };
            let temp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(w[i]);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }
        h0 = h0.wrapping_add(a);
        h1 = h1.wrapping_add(b);
        h2 = h2.wrapping_add(c);
        h3 = h3.wrapping_add(d);
        h4 = h4.wrapping_add(e);
    }

    let mut out = [0u8; 20];
    out[0..4].copy_from_slice(&h0.to_be_bytes());
    out[4..8].copy_from_slice(&h1.to_be_bytes());
    out[8..12].copy_from_slice(&h2.to_be_bytes());
    out[12..16].copy_from_slice(&h3.to_be_bytes());
    out[16..20].copy_from_slice(&h4.to_be_bytes());
    out
}

fn extract_tag(xml: &str, tag: &str) -> Option<String> {
    let lower = xml.to_lowercase();
    let needle = format!("{}>", tag.to_lowercase());
    let start_pos = lower.find(&needle)?;
    let content_start = start_pos + needle.len();
    let rest = &xml[content_start..];
    let end_tag = format!("</");
    let end_pos = rest.find(&end_tag)?;
    Some(rest[..end_pos].trim().to_string())
}

fn parse_port_from_xaddr(xaddr: &str) -> Option<u16> {
    let first = xaddr.split_whitespace().next()?;
    let u = url::Url::parse(first).ok()?;
    u.port().or(Some(80))
}

fn extract_scope_value(scopes: &str, key: &str) -> Option<String> {
    for token in scopes.split_whitespace() {
        let lower = token.to_lowercase();
        let needle = format!("/{}/", key.to_lowercase());
        if let Some(idx) = lower.find(&needle) {
            let val = &token[idx + needle.len()..];
            if !val.is_empty() {
                return Some(val.replace("%20", " "));
            }
        }
    }
    None
}

fn guess_brand_and_model(scopes: &str, xml: &str) -> (String, String) {
    let all = format!("{} {}", scopes, xml).to_lowercase();
    let hw = extract_scope_value(scopes, "hardware")
        .or_else(|| extract_scope_value(scopes, "name"))
        .unwrap_or_else(|| "IP Camera".to_string());

    let brand = if all.contains("imou")
        || hw.to_lowercase().starts_with("ipc-s")
        || hw.to_lowercase().starts_with("ipc-a")
        || hw.to_lowercase().starts_with("ipc-f")
    {
        "IMOU"
    } else if all.contains("dahua") || all.contains("dh-") {
        "Dahua"
    } else if all.contains("hikvision") || all.contains("ds-2cd") {
        "Hikvision"
    } else if all.contains("ezviz") || all.contains("cs-c") {
        "EZVIZ"
    } else if all.contains("kbvision") {
        "KBVision"
    } else if all.contains("uniview") || all.contains("unv") {
        "Uniview"
    } else {
        "ONVIF"
    };
    (brand.to_string(), hw)
}

/// Discovers real ONVIF Media Profiles (`GetProfiles`) and their RTSP stream URIs (`GetStreamUri`).
/// Returns list of `(channel_index, profile_name, rtsp_uri)`.
pub async fn discover_onvif_nvr_channels(
    host: &str,
    onvif_port: u16,
    username: &str,
    password: &str,
    max_channels: usize,
) -> Vec<(u16, String, String)> {
    let Ok(client) = reqwest::Client::builder()
        .timeout(Duration::from_millis(2200))
        .build()
    else {
        return Vec::new();
    };
    let port = if onvif_port == 0 { 80 } else { onvif_port };
    let media_url = format!("http://{host}:{port}/onvif/media_service");
    let soap_profiles = build_wsse_soap(
        username,
        password,
        r#"<trt:GetProfiles xmlns:trt="http://www.onvif.org/ver10/media/wsdl"/>"#,
    );
    let Ok(resp) = client
        .post(&media_url)
        .header("Content-Type", "application/soap+xml; charset=utf-8")
        .body(soap_profiles)
        .send()
        .await
    else {
        return Vec::new();
    };
    if !resp.status().is_success() {
        return Vec::new();
    }
    let Ok(xml) = resp.text().await else {
        return Vec::new();
    };

    let mut tokens: Vec<(String, String)> = Vec::new();
    for chunk in xml.split("Profiles ").skip(1) {
        if let Some(tok_idx) = chunk.find("token=\"") {
            let rest = &chunk[tok_idx + 7..];
            if let Some(end) = rest.find('"') {
                let tok = rest[..end].to_string();
                let name = extract_tag(chunk, "Name").unwrap_or_else(|| tok.clone());
                if !tok.is_empty() && !tokens.iter().any(|(t, _)| t == &tok) {
                    tokens.push((tok, name));
                }
            }
        }
        if tokens.len() >= max_channels {
            break;
        }
    }

    let mut results = Vec::new();
    for (idx, (tok, name)) in tokens.into_iter().enumerate() {
        let uri_body = format!(
            r#"<trt:GetStreamUri xmlns:trt="http://www.onvif.org/ver10/media/wsdl" xmlns:tt="http://www.onvif.org/ver10/schema"><trt:StreamSetup><tt:Stream>RTP-Unicast</tt:Stream><tt:Transport><tt:Protocol>RTSP</tt:Protocol></tt:Transport></trt:StreamSetup><trt:ProfileToken>{tok}</trt:ProfileToken></trt:GetStreamUri>"#
        );
        let soap_uri = build_wsse_soap(username, password, &uri_body);
        if let Ok(r2) = client
            .post(&media_url)
            .header("Content-Type", "application/soap+xml; charset=utf-8")
            .body(soap_uri)
            .send()
            .await
        {
            if r2.status().is_success() {
                if let Ok(u_xml) = r2.text().await {
                    if let Some(uri) = extract_tag(&u_xml, "Uri") {
                        let clean = uri.replace("&amp;", "&");
                        if clean.starts_with("rtsp://") {
                            results.push(((idx + 1) as u16, name, clean));
                        }
                    }
                }
            }
        }
    }
    results
}

fn subnet_mask_to_prefix(mask: &str) -> u8 {
    let mut bits = 0u8;
    for part in mask.trim().split('.') {
        if let Ok(oct) = part.parse::<u8>() {
            bits += oct.count_ones() as u8;
        }
    }
    if bits == 0 || bits > 32 { 24 } else { bits }
}

async fn send_onvif_device_soap(
    host: &str,
    onvif_port: u16,
    username: &str,
    password: &str,
    body_xml: &str,
) -> Result<String, String> {
    let client = reqwest::Client::builder()
        .danger_accept_invalid_certs(true)
        .timeout(Duration::from_millis(3500))
        .build()
        .map_err(|e| e.to_string())?;
    let port = if onvif_port == 0 { 80 } else { onvif_port };
    let url = format!("http://{}:{port}/onvif/device_service", host.trim());
    let envelope = build_wsse_soap(username, password, body_xml);
    let resp = client
        .post(&url)
        .header("Content-Type", "application/soap+xml; charset=utf-8")
        .body(envelope)
        .send()
        .await
        .map_err(|e| format!("ONVIF kết nối lỗi: {e}"))?;
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    if status.is_success() {
        Ok(text)
    } else {
        Err(format!("ONVIF HTTP {}: {}", status.as_u16(), extract_tag(&text, "Text").unwrap_or_else(|| text.chars().take(120).collect())))
    }
}

/// Fetches the first active ONVIF network interface token (e.g. `eth0`).
pub async fn get_network_interface_token(
    host: &str,
    onvif_port: u16,
    username: &str,
    password: &str,
) -> Result<String, String> {
    let xml = send_onvif_device_soap(
        host,
        onvif_port,
        username,
        password,
        r#"<tds:GetNetworkInterfaces xmlns:tds="http://www.onvif.org/ver10/device/wsdl"/>"#,
    )
    .await?;
    for chunk in xml.split("NetworkInterfaces ").skip(1) {
        if let Some(pos) = chunk.find("token=\"") {
            let rest = &chunk[pos + 7..];
            if let Some(end) = rest.find('"') {
                let tok = rest[..end].trim();
                if !tok.is_empty() {
                    return Ok(tok.to_string());
                }
            }
        }
    }
    Ok("eth0".to_string())
}

/// Updates IP/DHCP settings via ONVIF `SetNetworkInterfaces`.
pub async fn set_network_interfaces(
    host: &str,
    onvif_port: u16,
    username: &str,
    password: &str,
    dhcp: bool,
    new_ip: &str,
    subnet_mask: &str,
) -> Result<String, String> {
    let token = get_network_interface_token(host, onvif_port, username, password)
        .await
        .unwrap_or_else(|_| "eth0".to_string());
    let prefix = subnet_mask_to_prefix(subnet_mask);
    let ip_esc = xml_escape(new_ip.trim());
    let tok_esc = xml_escape(&token);
    let ipv4_cfg = if dhcp {
        "<tt:DHCP>true</tt:DHCP>".to_string()
    } else {
        format!(
            "<tt:Manual><tt:Address>{ip_esc}</tt:Address><tt:PrefixLength>{prefix}</tt:PrefixLength></tt:Manual><tt:DHCP>false</tt:DHCP>"
        )
    };
    let body = format!(
        r#"<tds:SetNetworkInterfaces xmlns:tds="http://www.onvif.org/ver10/device/wsdl" xmlns:tt="http://www.onvif.org/ver10/schema"><tds:InterfaceToken>{tok_esc}</tds:InterfaceToken><tds:NetworkInterface><tt:Enabled>true</tt:Enabled><tt:IPv4><tt:Enabled>true</tt:Enabled>{ipv4_cfg}</tt:IPv4></tds:NetworkInterface></tds:SetNetworkInterfaces>"#
    );
    let _ = send_onvif_device_soap(host, onvif_port, username, password, &body).await?;
    Ok(format!(
        "Đã cập nhật mạng qua ONVIF SetNetworkInterfaces ({token}: {} → {})",
        host,
        if dhcp { "DHCP" } else { new_ip.trim() }
    ))
}

/// Updates HTTP / HTTPS / RTSP service ports via ONVIF `SetNetworkProtocols`.
pub async fn set_network_protocols(
    host: &str,
    onvif_port: u16,
    username: &str,
    password: &str,
    http_port: Option<u16>,
    https_port: Option<u16>,
    rtsp_port: Option<u16>,
) -> Result<String, String> {
    let mut items = String::new();
    if let Some(p) = http_port.filter(|&x| x > 0) {
        items.push_str(&format!(
            "<tds:NetworkProtocols><tt:Name>HTTP</tt:Name><tt:Enabled>true</tt:Enabled><tt:Port>{p}</tt:Port></tds:NetworkProtocols>"
        ));
    }
    if let Some(p) = https_port.filter(|&x| x > 0) {
        items.push_str(&format!(
            "<tds:NetworkProtocols><tt:Name>HTTPS</tt:Name><tt:Enabled>true</tt:Enabled><tt:Port>{p}</tt:Port></tds:NetworkProtocols>"
        ));
    }
    if let Some(p) = rtsp_port.filter(|&x| x > 0) {
        items.push_str(&format!(
            "<tds:NetworkProtocols><tt:Name>RTSP</tt:Name><tt:Enabled>true</tt:Enabled><tt:Port>{p}</tt:Port></tds:NetworkProtocols>"
        ));
    }
    if items.is_empty() {
        return Err("Không có cổng mạng nào cần cập nhật.".to_string());
    }
    let body = format!(
        r#"<tds:SetNetworkProtocols xmlns:tds="http://www.onvif.org/ver10/device/wsdl" xmlns:tt="http://www.onvif.org/ver10/schema">{items}</tds:SetNetworkProtocols>"#
    );
    let _ = send_onvif_device_soap(host, onvif_port, username, password, &body).await?;
    Ok(format!("Đã cập nhật cổng dịch vụ qua ONVIF SetNetworkProtocols trên {host}"))
}

/// Configures NTP server (`SetNTP`) and switches clock mode to NTP (`SetSystemDateAndTime`).
pub async fn set_ntp(
    host: &str,
    onvif_port: u16,
    username: &str,
    password: &str,
    ntp_host: &str,
    from_dhcp: bool,
) -> Result<String, String> {
    let srv = if ntp_host.trim().is_empty() {
        "vn.pool.ntp.org"
    } else {
        ntp_host.trim()
    };
    let srv_esc = xml_escape(srv);
    let manual_block = if from_dhcp {
        String::new()
    } else {
        format!(
            "<tds:NTPManual><tt:Type>DNS</tt:Type><tt:DNSname>{srv_esc}</tt:DNSname></tds:NTPManual>"
        )
    };
    let ntp_body = format!(
        r#"<tds:SetNTP xmlns:tds="http://www.onvif.org/ver10/device/wsdl" xmlns:tt="http://www.onvif.org/ver10/schema"><tds:FromDHCP>{from_dhcp}</tds:FromDHCP>{manual_block}</tds:SetNTP>"#
    );
    let _ = send_onvif_device_soap(host, onvif_port, username, password, &ntp_body).await?;

    let dt_body = r#"<tds:SetSystemDateAndTime xmlns:tds="http://www.onvif.org/ver10/device/wsdl" xmlns:tt="http://www.onvif.org/ver10/schema"><tds:DateTimeType>NTP</tds:DateTimeType><tds:DaylightSavings>false</tds:DaylightSavings></tds:SetSystemDateAndTime>"#;
    let _ = send_onvif_device_soap(host, onvif_port, username, password, dt_body).await;
    Ok(format!("Đã bật NTP tự động ({srv}) qua ONVIF SetNTP + SetSystemDateAndTime trên {host}"))
}
