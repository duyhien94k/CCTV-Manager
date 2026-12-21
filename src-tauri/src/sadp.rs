//! Clean-room Multi-Vendor SADP / ConfigTool Engine (GPLv3, 100% pure Rust).
//! Supports Layer-2 / UDP Multicast discovery and network configuration across subnets:
//! - Hikvision / HiLook / EZVIZ SADP (UDP 239.255.255.250:37020)
//! - Dahua / KBVision / IMOU DHIP ConfigTool (UDP 239.255.255.250:37810)
//! - Standard ONVIF WS-Discovery (UDP 239.255.255.250:3702)

use crate::drivers;
use crate::platform;
use chrono::Local;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::net::{SocketAddr, UdpSocket};
use std::path::Path;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SadpDevice {
    pub id: String,
    pub protocol: String, // "SADP" | "DHIP" | "ONVIF"
    pub brand: String,
    pub model: String,
    pub device_type: String,
    pub ip: String,
    pub subnet_mask: String,
    pub gateway: String,
    pub mac: String,
    pub serial: String,
    pub firmware: String,
    pub http_port: u16,
    pub command_port: u16,
    pub rtsp_port: u16,
    pub dhcp: bool,
    pub activated: bool,
    pub same_subnet: bool,
    pub already_saved: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SadpModifyNetworkRequest {
    pub protocol: String,
    pub brand: String,
    pub current_ip: String,
    pub mac: String,
    pub new_ip: String,
    pub subnet_mask: String,
    pub gateway: String,
    pub http_port: u16,
    pub dhcp: bool,
    pub username: String,
    pub password: String,
    pub bind_ip: Option<String>,
    #[serde(default)]
    pub rtsp_port: Option<u16>,
    #[serde(default)]
    pub command_port: Option<u16>,
    #[serde(default)]
    pub https_port: Option<u16>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SadpBatchItem {
    pub protocol: String,
    pub brand: String,
    pub current_ip: String,
    pub mac: String,
    pub http_port: u16,
    pub model: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SadpBatchIpRequest {
    pub devices: Vec<SadpBatchItem>,
    pub start_ip: String,
    pub subnet_mask: String,
    pub gateway: String,
    pub dhcp: bool,
    pub username: String,
    pub password: String,
    pub bind_ip: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SadpActionOutcome {
    pub mac: String,
    pub old_ip: String,
    pub new_ip: String,
    pub ok: bool,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SadpActivateRequest {
    pub protocol: String,
    pub ip: String,
    pub mac: String,
    pub http_port: u16,
    pub new_password: String,
    pub bind_ip: Option<String>,
}

fn build_bind_addrs(bind_ip: Option<&str>) -> (Vec<String>, Vec<String>) {
    let explicit = bind_ip
        .map(|s| s.trim())
        .filter(|s| !s.is_empty() && *s != "all");

    let mut addrs = Vec::new();
    let mut local_ips = Vec::new();

    if let Some(ip) = explicit {
        addrs.push(format!("{ip}:0"));
        local_ips.push(ip.to_string());
    } else {
        for nic in crate::integrations::list_windows_nics() {
            let ip = nic.ip.trim().to_string();
            if !ip.is_empty() && !ip.starts_with("127.") {
                let a = format!("{ip}:0");
                if !addrs.contains(&a) {
                    addrs.push(a);
                    local_ips.push(ip);
                }
            }
        }
        if addrs.is_empty() {
            addrs.push("0.0.0.0:0".to_string());
        }
    }
    (addrs, local_ips)
}

fn is_same_slash24(ip: &str, local_ips: &[String]) -> bool {
    let p: Vec<&str> = ip.split('.').collect();
    if p.len() != 4 {
        return true;
    }
    let prefix = format!("{}.{}.{}.", p[0], p[1], p[2]);
    if local_ips.is_empty() {
        return true;
    }
    local_ips.iter().any(|l| l.starts_with(&prefix))
}

fn extract_tag(xml: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    if let Some(start) = xml.find(&open) {
        let rest = &xml[start + open.len()..];
        if let Some(end) = rest.find(&close) {
            let val = rest[..end].trim();
            if !val.is_empty() {
                return Some(val.to_string());
            }
        }
    }
    // Also handle namespace-prefixed tags like <d:XAddrs>
    let suf_open = format!(":{tag}>");
    let suf_close = format!(":{tag}>");
    if let Some(s) = xml.find(&suf_open) {
        let rest = &xml[s + suf_open.len()..];
        if let Some(e) = rest.find(&suf_close) {
            if let Some(lt) = rest[..e].rfind("</") {
                let val = rest[..lt].trim();
                if !val.is_empty() {
                    return Some(val.to_string());
                }
            }
        }
    }
    None
}

fn build_dhip_packet(json_payload: &[u8]) -> Vec<u8> {
    let mut pkt = Vec::with_capacity(32 + json_payload.len());
    pkt.extend_from_slice(&[0x20, 0x00, 0x00, 0x00, 0x44, 0x48, 0x49, 0x50]);
    pkt.extend_from_slice(&[0u8; 8]);
    let len_le = (json_payload.len() as u32).to_le_bytes();
    pkt.extend_from_slice(&len_le);
    pkt.extend_from_slice(&[0u8; 4]);
    pkt.extend_from_slice(&len_le);
    pkt.extend_from_slice(&[0u8; 4]);
    pkt.extend_from_slice(json_payload);
    pkt
}

/// Discovers devices via Hikvision SADP (37020), Dahua/IMOU DHIP (37810), and ONVIF (3702)
/// across all selected network interfaces, including devices on different IP subnets!
pub fn sadp_discover_devices(
    existing_ips: &[String],
    bind_ip: Option<&str>,
) -> Result<Vec<SadpDevice>, String> {
    let (bind_addrs, local_ips) = build_bind_addrs(bind_ip);
    let mut sockets: Vec<UdpSocket> = Vec::new();
    for addr in &bind_addrs {
        if let Ok(sock) = UdpSocket::bind(addr) {
            let _ = sock.set_read_timeout(Some(Duration::from_millis(85)));
            let _ = sock.set_broadcast(true);
            sockets.push(sock);
        }
    }
    if sockets.is_empty() {
        let sock = UdpSocket::bind("0.0.0.0:0").map_err(|e| format!("UDP bind failed: {e}"))?;
        let _ = sock.set_read_timeout(Some(Duration::from_millis(100)));
        let _ = sock.set_broadcast(true);
        sockets.push(sock);
    }

    // 1. Hikvision SADP Probe (UDP 37020)
    let sadp_uuid = uuid::Uuid::new_v4();
    let sadp_probe = format!(
        r#"<?xml version="1.0" encoding="utf-8"?><Probe><Uuid>{sadp_uuid}</Uuid><Types>inquiry</Types></Probe>"#
    );
    let sadp_mcast: SocketAddr = SocketAddr::from(([239, 255, 255, 250], 37020));

    // 2. Dahua / KBVision / IMOU DHIP Discovery (UDP 37810)
    let dhip_pkt = build_dhip_packet(br#"{"method":"DHDiscover.search","params":{"mac":"","uni":1}}"#);
    let dhip_mcast: SocketAddr = SocketAddr::from(([239, 255, 255, 250], 37810));

    // 3. ONVIF WS-Discovery (UDP 3702)
    let onvif_uuid = uuid::Uuid::new_v4();
    let onvif_probe = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><e:Envelope xmlns:e="http://www.w3.org/2003/05/soap-envelope" xmlns:w="http://schemas.xmlsoap.org/ws/2004/08/addressing" xmlns:d="http://schemas.xmlsoap.org/ws/2005/04/discovery" xmlns:dn="http://www.onvif.org/ver10/network/wsdl"><e:Header><w:MessageID>uuid:{onvif_uuid}</w:MessageID><w:To e:mustUnderstand="true">urn:schemas-xmlsoap-org:ws:2005:04:discovery</w:To><w:Action a:mustUnderstand="true" xmlns:a="http://schemas.xmlsoap.org/ws/2004/08/addressing">http://schemas.xmlsoap.org/ws/2005/04/discovery/Probe</w:Action></e:Header><e:Body><d:Probe><d:Types>dn:NetworkVideoTransmitter</d:Types></d:Probe></e:Body></e:Envelope>"#
    );
    let onvif_mcast: SocketAddr = SocketAddr::from(([239, 255, 255, 250], 3702));
    let sadp_bcast: SocketAddr = SocketAddr::from(([255, 255, 255, 255], 37020));
    let dhip_bcast: SocketAddr = SocketAddr::from(([255, 255, 255, 255], 37810));

    // 4. XMEye / iCSee / Xiongmai DVRIP UDP Discovery (UDP 34569, msg_id=1530)
    let mut xmeye_pkt = vec![0u8; 20];
    xmeye_pkt[0] = 0xFF; // head flag
    xmeye_pkt[14] = 0xFA; // 1530 LE low byte
    xmeye_pkt[15] = 0x05; // 1530 LE high byte
    let xmeye_bcast: SocketAddr = SocketAddr::from(([255, 255, 255, 255], 34569));

    for _round in 0..2 {
        for sock in &sockets {
            let _ = sock.send_to(sadp_probe.as_bytes(), sadp_mcast);
            let _ = sock.send_to(sadp_probe.as_bytes(), sadp_bcast);
            let _ = sock.send_to(&dhip_pkt, dhip_mcast);
            let _ = sock.send_to(&dhip_pkt, dhip_bcast);
            let _ = sock.send_to(onvif_probe.as_bytes(), onvif_mcast);
            let _ = sock.send_to(&xmeye_pkt, xmeye_bcast);
        }
        std::thread::sleep(Duration::from_millis(120));
    }

    let mut found: HashMap<String, SadpDevice> = HashMap::new();
    let mut buf = [0u8; 8192];
    let deadline = Instant::now() + Duration::from_millis(2400);

    while Instant::now() < deadline {
        for sock in &sockets {
            if Instant::now() >= deadline {
                break;
            }
            let Ok((len, src)) = sock.recv_from(&mut buf) else {
                continue;
            };
            let src_ip = src.ip().to_string();
            let raw = String::from_utf8_lossy(&buf[..len]).to_string();

            // A. Hikvision SADP ProbeMatch
            if raw.contains("<ProbeMatch>") && (raw.contains("<DeviceSN>") || raw.contains("<MAC>"))
            {
                let ip = extract_tag(&raw, "IPv4Address").unwrap_or_else(|| src_ip.clone());
                let mask = extract_tag(&raw, "IPv4SubnetMask")
                    .unwrap_or_else(|| "255.255.255.0".to_string());
                let gw = extract_tag(&raw, "IPv4Gateway").unwrap_or_default();
                let mac = extract_tag(&raw, "MAC").unwrap_or_default().to_uppercase();
                let serial = extract_tag(&raw, "DeviceSN").unwrap_or_default();
                let model = extract_tag(&raw, "DeviceDescription")
                    .unwrap_or_else(|| "Hikvision".to_string());
                let dev_type = extract_tag(&raw, "DeviceType").unwrap_or_else(|| "IPC/NVR".to_string());
                let firmware = extract_tag(&raw, "SoftwareVersion").unwrap_or_default();
                let http_port = extract_tag(&raw, "HttpPort")
                    .and_then(|s| s.parse::<u16>().ok())
                    .unwrap_or(80);
                let command_port = extract_tag(&raw, "CommandPort")
                    .and_then(|s| s.parse::<u16>().ok())
                    .unwrap_or(8000);
                let dhcp = extract_tag(&raw, "DHCP")
                    .map(|v| v.eq_ignore_ascii_case("true"))
                    .unwrap_or(false);
                let activated = extract_tag(&raw, "Activated")
                    .map(|v| !v.eq_ignore_ascii_case("false"))
                    .unwrap_or(true);
                let brand = if model.to_uppercase().contains("HILOOK") {
                    "HiLook"
                } else if model.to_uppercase().contains("CS-") || model.to_uppercase().contains("EZVIZ") {
                    "EZVIZ"
                } else {
                    "Hikvision"
                };

                let key = if !mac.is_empty() { mac.clone() } else { ip.clone() };
                found.insert(
                    key.clone(),
                    SadpDevice {
                        id: key,
                        protocol: "SADP".to_string(),
                        brand: brand.to_string(),
                        model,
                        device_type: dev_type,
                        same_subnet: is_same_slash24(&ip, &local_ips),
                        already_saved: existing_ips.iter().any(|e| e == &ip),
                        ip,
                        subnet_mask: mask,
                        gateway: gw,
                        mac,
                        serial,
                        firmware,
                        http_port,
                        command_port,
                        rtsp_port: 554,
                        dhcp,
                        activated,
                    },
                );
                continue;
            }

            // B. Dahua / KBVision / IMOU DHIP JSON response
            if let Some(js) = raw.find('{') {
                if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw[js..]) {
                    let dev = &val["params"]["deviceInfo"];
                    if dev.is_object() {
                        let ipv4 = &dev["IPv4Address"];
                        let ip = ipv4["IPAddress"]
                            .as_str()
                            .filter(|s| !s.is_empty())
                            .map(|s| s.to_string())
                            .unwrap_or_else(|| src_ip.clone());
                        let mask = ipv4["SubnetMask"]
                            .as_str()
                            .filter(|s| !s.is_empty())
                            .unwrap_or("255.255.255.0")
                            .to_string();
                        let gw = ipv4["DefaultGateway"]
                            .as_str()
                            .unwrap_or("")
                            .to_string();
                        let dhcp = ipv4["DhcpEnable"].as_bool().unwrap_or(false);
                        let mac = val["params"]["mac"]
                            .as_str()
                            .filter(|s| !s.is_empty())
                            .or_else(|| val["mac"].as_str())
                            .unwrap_or("")
                            .to_uppercase();
                        let model = dev["DeviceType"]
                            .as_str()
                            .or_else(|| dev["MachineName"].as_str())
                            .unwrap_or("Dahua")
                            .to_string();
                        let serial = dev["SerialNo"].as_str().unwrap_or("").to_string();
                        let firmware = dev["Version"].as_str().unwrap_or("").to_string();
                        let http_port = dev["HttpPort"].as_u64().unwrap_or(80) as u16;
                        let command_port = dev["Port"].as_u64().unwrap_or(37777) as u16;
                        let rtsp_port = dev["RtspPort"].as_u64().unwrap_or(554) as u16;
                        let raw_dev_class = dev["DeviceClass"].as_str().unwrap_or("");
                        let dev_type = if raw_dev_class.eq_ignore_ascii_case("TS") {
                            "PoE Switch".to_string()
                        } else if !raw_dev_class.is_empty() {
                            raw_dev_class.to_string()
                        } else {
                            "IPC/NVR".to_string()
                        };
                        let init_val = dev["Init"].as_i64().unwrap_or(1);
                        let activated = init_val != 0;
                        let vendor = dev["Vendor"].as_str().unwrap_or("").to_lowercase();
                        let m_up = model.to_uppercase();
                        let brand = if m_up.starts_with("IPC-S")
                            || m_up.starts_with("IPC-A")
                            || m_up.starts_with("IPC-F")
                            || m_up.starts_with("IPC-C")
                            || vendor.contains("imou")
                        {
                            "IMOU"
                        } else if m_up.starts_with("KX-") || vendor.contains("kb") {
                            "KBVision"
                        } else {
                            "Dahua"
                        };

                        let key = if !mac.is_empty() { mac.clone() } else { ip.clone() };
                        found.insert(
                            key.clone(),
                            SadpDevice {
                                id: key,
                                protocol: "DHIP".to_string(),
                                brand: brand.to_string(),
                                model,
                                device_type: dev_type,
                                same_subnet: is_same_slash24(&ip, &local_ips),
                                already_saved: existing_ips.iter().any(|e| e == &ip),
                                ip,
                                subnet_mask: mask,
                                gateway: gw,
                                mac,
                                serial,
                                firmware,
                                http_port,
                                command_port,
                                rtsp_port,
                                dhcp,
                                activated,
                            },
                        );
                        continue;
                    }

                    // B2. XMEye / iCSee / Xiongmai DVRIP NetWork.NetCommon discovery reply
                    let xm = &val["NetWork.NetCommon"];
                    if xm.is_object() {
                        let decode_ip = |v: &serde_json::Value| -> String {
                            let s = v.as_str().unwrap_or("").trim();
                            if s.contains('.') {
                                return s.to_string();
                            }
                            if let Some(hex_s) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
                                if let Ok(n) = u32::from_str_radix(hex_s, 16) {
                                    let b = n.to_le_bytes();
                                    return format!("{}.{}.{}.{}", b[0], b[1], b[2], b[3]);
                                }
                            }
                            String::new()
                        };
                        let ip_d = decode_ip(&xm["HostIP"]);
                        let ip = if ip_d.is_empty() { src_ip.clone() } else { ip_d };
                        let mask_d = decode_ip(&xm["Submask"]);
                        let mask = if mask_d.is_empty() { "255.255.255.0".to_string() } else { mask_d };
                        let gw = decode_ip(&xm["GateWay"]);
                        let mac = xm["MAC"].as_str().unwrap_or("").to_uppercase();
                        let serial = xm["SN"].as_str().unwrap_or("").to_string();
                        let model = xm["HostName"]
                            .as_str()
                            .filter(|s| !s.is_empty())
                            .unwrap_or("XMEye / DVRIP")
                            .to_string();
                        let http_port = xm["HttpPort"].as_u64().unwrap_or(80) as u16;
                        let tcp_port = xm["TCPPort"].as_u64().unwrap_or(34567) as u16;
                        let key = if !mac.is_empty() { mac.clone() } else { ip.clone() };
                        found.insert(
                            key.clone(),
                            SadpDevice {
                                id: key,
                                protocol: "DVRIP".to_string(),
                                brand: "XMEye".to_string(),
                                model,
                                device_type: "DVR/IPC".to_string(),
                                same_subnet: is_same_slash24(&ip, &local_ips),
                                already_saved: existing_ips.iter().any(|e| e == &ip),
                                ip,
                                subnet_mask: mask,
                                gateway: gw,
                                mac,
                                serial,
                                firmware: String::new(),
                                http_port,
                                command_port: tcp_port,
                                rtsp_port: 554,
                                dhcp: false,
                                activated: true,
                            },
                        );
                        continue;
                    }
                }
            }

            // C. Standard ONVIF ProbeMatch
            if raw.contains("ProbeMatch") && raw.contains("XAddrs") {
                let xaddr = extract_tag(&raw, "XAddrs").unwrap_or_default();
                let scopes = extract_tag(&raw, "Scopes").unwrap_or_default();
                let mut http_port = 80u16;
                if let Some(after_proto) = xaddr.split("://").nth(1) {
                    if let Some(host_port) = after_proto.split('/').next() {
                        if let Some((_, p)) = host_port.rsplit_once(':') {
                            if let Ok(parsed) = p.parse::<u16>() {
                                http_port = parsed;
                            }
                        }
                    }
                }
                let lower = scopes.to_lowercase();
                let brand = if lower.contains("hikvision") {
                    "Hikvision"
                } else if lower.contains("dahua") {
                    "Dahua"
                } else if lower.contains("imou") {
                    "IMOU"
                } else if lower.contains("uniview") || lower.contains("unv") {
                    "UNV"
                } else if lower.contains("tiandy") {
                    "Tiandy"
                } else if lower.contains("tapo") || lower.contains("tp-link") {
                    "TP-Link"
                } else {
                    "ONVIF"
                };
                let model = scopes
                    .split_whitespace()
                    .find(|s| s.to_lowercase().contains("/hardware/") || s.to_lowercase().contains("/name/"))
                    .and_then(|s| s.rsplit('/').next())
                    .unwrap_or("ONVIF IPC")
                    .replace("%20", " ");

                // Do not overwrite richer SADP/DHIP record for same IP
                if found.values().any(|d| d.ip == src_ip) {
                    continue;
                }
                found.insert(
                    src_ip.clone(),
                    SadpDevice {
                        id: src_ip.clone(),
                        protocol: "ONVIF".to_string(),
                        brand: brand.to_string(),
                        model,
                        device_type: "ONVIF".to_string(),
                        same_subnet: is_same_slash24(&src_ip, &local_ips),
                        already_saved: existing_ips.iter().any(|e| e == &src_ip),
                        ip: src_ip,
                        subnet_mask: "255.255.255.0".to_string(),
                        gateway: String::new(),
                        mac: String::new(),
                        serial: String::new(),
                        firmware: String::new(),
                        http_port,
                        command_port: http_port,
                        rtsp_port: 554,
                        dhcp: false,
                        activated: true,
                    },
                );
            }
        }
    }

    let mut out: Vec<SadpDevice> = found.into_values().collect();
    out.sort_by(|a, b| a.ip.cmp(&b.ip));
    Ok(out)
}

fn send_sadp_udp_exchange(
    xml_payload: &str,
    bind_ip: Option<&str>,
    expect_mac: &str,
) -> Result<String, String> {
    let (bind_addrs, _) = build_bind_addrs(bind_ip);
    let mcast: SocketAddr = SocketAddr::from(([239, 255, 255, 250], 37020));
    let mut sockets = Vec::new();
    for a in &bind_addrs {
        if let Ok(s) = UdpSocket::bind(a) {
            let _ = s.set_read_timeout(Some(Duration::from_millis(120)));
            let _ = s.set_broadcast(true);
            let _ = s.send_to(xml_payload.as_bytes(), mcast);
            sockets.push(s);
        }
    }
    if sockets.is_empty() {
        return Err("Không mở được UDP socket cho SADP".to_string());
    }

    let mac_norm = expect_mac.replace(':', "-").to_uppercase();
    let mut buf = [0u8; 8192];
    let deadline = Instant::now() + Duration::from_millis(2200);
    while Instant::now() < deadline {
        for s in &sockets {
            if let Ok((n, _)) = s.recv_from(&mut buf) {
                let txt = String::from_utf8_lossy(&buf[..n]).to_string();
                let upper = txt.to_uppercase();
                if mac_norm.is_empty()
                    || upper.contains(&mac_norm)
                    || upper.contains(&expect_mac.replace('-', ":").to_uppercase())
                    || txt.contains("<Result>")
                    || txt.contains("<EncryptString>")
                {
                    return Ok(txt);
                }
            }
        }
    }
    Err("Thiết bị không phản hồi gói tin SADP (kiểm tra dây LAN / mật khẩu / firmware)".to_string())
}

/// Modifies IP / Subnet / Gateway / DHCP via SADP Multicast (cross-subnet!), ISAPI, or Dahua CGI.
pub async fn sadp_modify_network(req: SadpModifyNetworkRequest) -> Result<String, String> {
    if !req.dhcp && req.new_ip.trim().is_empty() {
        return Err("Vui lòng nhập địa chỉ IP mới hoặc bật DHCP.".to_string());
    }
    let mask = if req.subnet_mask.trim().is_empty() {
        "255.255.255.0"
    } else {
        req.subnet_mask.trim()
    };
    let gw = req.gateway.trim();
    let http_port = if req.http_port == 0 { 80 } else { req.http_port };

    // 1. Hikvision SADP Multicast Update (works even when camera is on a different IP subnet!)
    if req.protocol.eq_ignore_ascii_case("SADP")
        || req.brand.to_lowercase().contains("hik")
        || req.brand.to_lowercase().contains("hilook")
    {
        let uuid_s = uuid::Uuid::new_v4();
        let mac_sadp = req.mac.replace(':', "-").to_lowercase();
        let dhcp_str = if req.dhcp { "true" } else { "false" };
        let xml = format!(
            r#"<?xml version="1.0" encoding="utf-8"?><Probe><Uuid>{uuid_s}</Uuid><Types>update</Types><PWErrorParse>true</PWErrorParse><MAC>{mac_sadp}</MAC><Password>{pwd}</Password><IPv4Address>{ip}</IPv4Address><IPv4SubnetMask>{mask}</IPv4SubnetMask><IPv4Gateway>{gw}</IPv4Gateway><HttpPort>{http_port}</HttpPort><DHCP>{dhcp_str}</DHCP></Probe>"#,
            pwd = xml_escape(&req.password),
            ip = req.new_ip.trim(),
        );

        let bind_c = req.bind_ip.clone();
        let mac_c = req.mac.clone();
        let sadp_res = tokio::task::spawn_blocking(move || {
            send_sadp_udp_exchange(&xml, bind_c.as_deref(), &mac_c)
        })
        .await
        .unwrap_or_else(|e| Err(e.to_string()));

        if let Ok(resp_xml) = sadp_res {
            let result = extract_tag(&resp_xml, "Result")
                .or_else(|| extract_tag(&resp_xml, "StatusString"))
                .unwrap_or_default()
                .to_lowercase();
            if result.contains("success") || result.contains("ok") {
                return Ok(format!(
                    "Đã đổi IP thành công qua SADP Multicast ({} → {})!",
                    req.current_ip,
                    if req.dhcp { "DHCP" } else { req.new_ip.trim() }
                ));
            }
            if result.contains("password") || result.contains("denied") || result.contains("auth") {
                return Err("Sai mật khẩu quản trị thiết bị Hikvision!".to_string());
            }
        }

        // Fallback: Hikvision ISAPI HTTP PUT (when on same subnet)
        if !req.current_ip.trim().is_empty() {
            let path = "/ISAPI/System/Network/interfaces/1";
            let url = format!("http://{}:{}{path}", req.current_ip.trim(), http_port);
            let mode = if req.dhcp { "dynamic" } else { "static" };
            let body = format!(
                r#"<?xml version="1.0" encoding="UTF-8"?><NetworkInterface version="2.0" xmlns="http://www.hikvision.com/ver20/XMLSchema"><id>1</id><IPAddress><ipVersion>v4</ipVersion><addressingType>{mode}</addressingType><ipAddress>{}</ipAddress><subnetMask>{mask}</subnetMask><DefaultGateway><ipAddress>{gw}</ipAddress></DefaultGateway></IPAddress></NetworkInterface>"#,
                req.new_ip.trim()
            );
            let user = if req.username.trim().is_empty() { "admin" } else { req.username.trim() };
            if send_digest_http("PUT", &url, path, user, &req.password, Some(body)).await? {
                return Ok(format!(
                    "Đã cập nhật IP qua Hikvision ISAPI ({} → {})!",
                    req.current_ip,
                    if req.dhcp { "DHCP" } else { req.new_ip.trim() }
                ));
            }
        }
        return Err("Không đổi được IP thiết bị Hikvision. Kiểm tra lại mật khẩu admin hoặc đảm bảo thiết bị đã Kích hoạt (Activated).".to_string());
    }

    // 2. Dahua / KBVision / IMOU: HTTP CGI ConfigManager (same subnet) + DHIP Multicast fallback
    if req.protocol.eq_ignore_ascii_case("DHIP")
        || req.brand.to_lowercase().contains("dahua")
        || req.brand.to_lowercase().contains("kb")
        || req.brand.to_lowercase().contains("imou")
    {
        let user = if req.username.trim().is_empty() { "admin" } else { req.username.trim() };
        let path = format!(
            "/cgi-bin/configManager.cgi?action=setConfig&Network.eth0.DhcpEnable={}&Network.eth0.IPAddress={}&Network.eth0.SubnetMask={}&Network.eth0.DefaultGateway={}",
            if req.dhcp { "true" } else { "false" },
            req.new_ip.trim(),
            mask,
            gw
        );
        let url = format!("http://{}:{}{path}", req.current_ip.trim(), http_port);
        if send_digest_http("GET", &url, &path, user, &req.password, None)
            .await
            .unwrap_or(false)
        {
            return Ok(format!(
                "Đã đổi IP thành công qua Dahua/IMOU CGI ({} → {})!",
                req.current_ip,
                if req.dhcp { "DHCP" } else { req.new_ip.trim() }
            ));
        }

        // Cross-subnet DHIP Multicast + Broadcast modify packet with reply check
        let mut dev_info = serde_json::json!({
            "HttpPort": http_port,
            "IPv4Address": {
                "DhcpEnable": req.dhcp,
                "IPAddress": req.new_ip.trim(),
                "SubnetMask": mask,
                "DefaultGateway": gw
            }
        });
        if let Some(rp) = req.rtsp_port.filter(|&p| p > 0) {
            dev_info["RtspPort"] = serde_json::json!(rp);
        }
        if let Some(cp) = req.command_port.filter(|&p| p > 0) {
            dev_info["Port"] = serde_json::json!(cp);
        }
        let dhip_json = serde_json::json!({
            "method": "DHDiscover.modify",
            "params": {
                "mac": req.mac.to_lowercase(),
                "userName": user,
                "password": req.password,
                "deviceInfo": dev_info
            }
        })
        .to_string();
        let pkt = build_dhip_packet(dhip_json.as_bytes());
        let bind_c = req.bind_ip.clone();
        let dhip_res = tokio::task::spawn_blocking(move || {
            let (addrs, _) = build_bind_addrs(bind_c.as_deref());
            let mcast: SocketAddr = SocketAddr::from(([239, 255, 255, 250], 37810));
            let bcast: SocketAddr = SocketAddr::from(([255, 255, 255, 255], 37810));
            let mut socks = Vec::new();
            let mut sent_any = false;
            for a in addrs {
                if let Ok(s) = UdpSocket::bind(a) {
                    let _ = s.set_broadcast(true);
                    let _ = s.set_read_timeout(Some(Duration::from_millis(250)));
                    if s.send_to(&pkt, mcast).is_ok() {
                        sent_any = true;
                    }
                    let _ = s.send_to(&pkt, bcast);
                    socks.push(s);
                }
            }
            if !sent_any {
                return Err("Không gửi được gói DHIP UDP".to_string());
            }
            let deadline = Instant::now() + Duration::from_millis(1200);
            let mut buf = [0u8; 4096];
            while Instant::now() < deadline {
                for s in &socks {
                    if let Ok((len, _)) = s.recv_from(&mut buf) {
                        let raw = String::from_utf8_lossy(&buf[..len]);
                        if let Some(js) = raw.find('{') {
                            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw[js..]) {
                                if let Some(ok_flag) = v["result"].as_bool() {
                                    return Ok(Some((ok_flag, raw[js..].to_string())));
                                }
                            }
                        }
                    }
                }
            }
            Ok(None)
        })
        .await
        .unwrap_or_else(|e| Err(e.to_string()));
        match dhip_res {
            Ok(Some((true, _))) => {
                return Ok(format!(
                    "Đã đổi IP thành công qua DHIP ({} → {})!",
                    req.current_ip,
                    if req.dhcp { "DHCP" } else { req.new_ip.trim() }
                ));
            }
            Ok(Some((false, raw))) => {
                return Err(format!(
                    "Thiết bị Dahua/IMOU từ chối đổi IP qua DHIP (kiểm tra mật khẩu/chính sách bảo mật): {}",
                    raw.chars().take(120).collect::<String>()
                ));
            }
            Ok(None) => {
                return Ok(format!(
                    "Đã gửi gói DHIP đổi IP ({} → {}) nhưng chưa nhận phản hồi xác nhận — hãy bấm Quét lại sau 3 giây để kiểm tra!",
                    req.current_ip,
                    if req.dhcp { "DHCP" } else { req.new_ip.trim() }
                ));
            }
            Err(_) => {}
        }
        return Err("Không đổi được IP thiết bị Dahua/IMOU (kiểm tra tài khoản/mật khẩu hoặc cùng lớp mạng).".to_string());
    }

    // 3. ONVIF SOAP fallback (same subnet): SetNetworkInterfaces + optional SetNetworkProtocols
    let user = if req.username.trim().is_empty() { "admin" } else { req.username.trim() };
    let mut onvif_msgs = Vec::new();
    match crate::onvif::set_network_interfaces(
        req.current_ip.trim(),
        http_port,
        user,
        &req.password,
        req.dhcp,
        req.new_ip.trim(),
        mask,
    )
    .await
    {
        Ok(m) => onvif_msgs.push(m),
        Err(e) => {
            return Err(format!(
                "Không đổi được IP thiết bị ONVIF ({}) — kiểm tra tài khoản/mật khẩu hoặc mở Web cấu hình trực tiếp: {e}",
                req.current_ip
            ));
        }
    }
    if req.rtsp_port.is_some() || req.https_port.is_some() {
        let target_ip = if req.dhcp { req.current_ip.trim() } else { req.new_ip.trim() };
        if let Ok(pm) = crate::onvif::set_network_protocols(
            target_ip,
            http_port,
            user,
            &req.password,
            Some(http_port),
            req.https_port,
            req.rtsp_port,
        )
        .await
        {
            onvif_msgs.push(pm);
        }
    }
    Ok(onvif_msgs.join(" · "))
}

/// Batch sequential IP assignment (`start_ip`, `.start+1`, `.start+2`, ...).
pub async fn sadp_batch_modify_ip(req: SadpBatchIpRequest) -> Result<Vec<SadpActionOutcome>, String> {
    let octets: Vec<u8> = req
        .start_ip
        .trim()
        .split('.')
        .filter_map(|p| p.parse::<u8>().ok())
        .collect();
    if octets.len() != 4 {
        return Err("IP bắt đầu không hợp lệ (VD: 192.168.1.101).".to_string());
    }
    let mut results = Vec::new();
    for (idx, dev) in req.devices.iter().enumerate() {
        let last = octets[3] as usize + idx;
        if last > 254 {
            results.push(SadpActionOutcome {
                mac: dev.mac.clone(),
                old_ip: dev.current_ip.clone(),
                new_ip: String::new(),
                ok: false,
                message: "Vượt quá dải IP .254".to_string(),
            });
            continue;
        }
        let target_ip = format!("{}.{}.{}.{}", octets[0], octets[1], octets[2], last);
        let single = SadpModifyNetworkRequest {
            protocol: dev.protocol.clone(),
            brand: dev.brand.clone(),
            current_ip: dev.current_ip.clone(),
            mac: dev.mac.clone(),
            new_ip: target_ip.clone(),
            subnet_mask: req.subnet_mask.clone(),
            gateway: req.gateway.clone(),
            http_port: dev.http_port,
            dhcp: req.dhcp,
            username: req.username.clone(),
            password: req.password.clone(),
            bind_ip: req.bind_ip.clone(),
            rtsp_port: None,
            command_port: None,
            https_port: None,
        };
        match sadp_modify_network(single).await {
            Ok(msg) => results.push(SadpActionOutcome {
                mac: dev.mac.clone(),
                old_ip: dev.current_ip.clone(),
                new_ip: target_ip,
                ok: true,
                message: msg,
            }),
            Err(e) => results.push(SadpActionOutcome {
                mac: dev.mac.clone(),
                old_ip: dev.current_ip.clone(),
                new_ip: target_ip,
                ok: false,
                message: e,
            }),
        }
    }
    Ok(results)
}

/// Activates a brand-new Inactive Hikvision device via SADP UDP Multicast or ISAPI.
pub async fn sadp_activate_device(req: SadpActivateRequest) -> Result<String, String> {
    let pwd = req.new_password.trim();
    if pwd.len() < 8 || pwd.len() > 16 {
        return Err("Mật khẩu kích hoạt Hikvision phải dài từ 8 đến 16 ký tự (gồm chữ + số).".to_string());
    }
    let uuid_s = uuid::Uuid::new_v4();
    let mac_sadp = req.mac.replace(':', "-").to_lowercase();
    let xml = format!(
        r#"<?xml version="1.0" encoding="utf-8"?><Probe><Uuid>{uuid_s}</Uuid><Types>activate</Types><MAC>{mac_sadp}</MAC><Password>{}</Password></Probe>"#,
        xml_escape(pwd)
    );
    let bind_c = req.bind_ip.clone();
    let mac_c = req.mac.clone();
    let sadp_res = tokio::task::spawn_blocking(move || {
        send_sadp_udp_exchange(&xml, bind_c.as_deref(), &mac_c)
    })
    .await
    .unwrap_or_else(|e| Err(e.to_string()));

    if let Ok(resp) = sadp_res {
        let lower = resp.to_lowercase();
        if lower.contains("success") || lower.contains("<result>ok") {
            return Ok(format!(
                "Đã kích hoạt (Activate) thành công thiết bị {} ({})!",
                req.ip, req.mac
            ));
        }
    }

    // Fallback: ISAPI /ISAPI/System/activate
    let http_port = if req.http_port == 0 { 80 } else { req.http_port };
    let url = format!("http://{}:{http_port}/ISAPI/System/activate", req.ip.trim());
    let body = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><ActivateInfo version="2.0" xmlns="http://www.isapi.org/ver20/XMLSchema"><password>{}</password></ActivateInfo>"#,
        xml_escape(pwd)
    );
    let client = reqwest::Client::builder()
        .danger_accept_invalid_certs(true)
        .timeout(Duration::from_secs(4))
        .build()
        .map_err(|e| e.to_string())?;
    if let Ok(r) = client
        .put(&url)
        .header("Content-Type", "application/xml")
        .body(body)
        .send()
        .await
    {
        if r.status().is_success() {
            return Ok(format!("Đã kích hoạt thành công thiết bị {} qua ISAPI!", req.ip));
        }
    }

    Err("Không kích hoạt được thiết bị (thiết bị có thể đã kích hoạt sẵn hoặc dùng chuẩn mã hóa mới — hãy mở Web/IE để kích hoạt).".to_string())
}

/// Exports Hikvision Password Reset Request XML (`EncryptString`) for vendor recovery.
pub async fn sadp_export_reset_xml(
    app_data_dir: &Path,
    mac: String,
    ip: String,
    serial: String,
    bind_ip: Option<String>,
) -> Result<String, String> {
    let uuid_s = uuid::Uuid::new_v4();
    let mac_sadp = mac.replace(':', "-").to_lowercase();
    let probe = format!(
        r#"<?xml version="1.0" encoding="utf-8"?><Probe><Uuid>{uuid_s}</Uuid><Types>getencryptstring</Types><MAC>{mac_sadp}</MAC></Probe>"#
    );
    let mac_c = mac.clone();
    let resp = tokio::task::spawn_blocking(move || {
        send_sadp_udp_exchange(&probe, bind_ip.as_deref(), &mac_c)
    })
    .await
    .unwrap_or_else(|e| Err(e.to_string()))?;

    let enc = extract_tag(&resp, "EncryptString")
        .or_else(|| extract_tag(&resp, "Challenge"))
        .ok_or_else(|| "Thiết bị không trả về mã EncryptString (có thể không phải Hikvision hoặc firmware không hỗ trợ SADP Reset).".to_string())?;

    let dir = app_data_dir.join("sadp_reset");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let safe_sn = if serial.trim().is_empty() {
        ip.replace('.', "_")
    } else {
        serial
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .collect()
    };
    let path = dir.join(format!("ResetPassword_{safe_sn}.xml"));
    let out_xml = format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<DeviceResetRequest>
  <DeviceSN>{}</DeviceSN>
  <MAC>{}</MAC>
  <IPv4Address>{}</IPv4Address>
  <EncryptString>{}</EncryptString>
  <ExportedAt>{}</ExportedAt>
</DeviceResetRequest>"#,
        xml_escape(&serial),
        xml_escape(&mac),
        xml_escape(&ip),
        xml_escape(&enc),
        Local::now().format("%Y-%m-%d %H:%M:%S")
    );
    std::fs::write(&path, out_xml).map_err(|e| e.to_string())?;
    platform::open_folder(&dir);
    Ok(path.to_string_lossy().to_string())
}

/// Exports discovered SADP/DHIP/ONVIF device list to Excel-friendly UTF-8 BOM CSV.
pub fn sadp_export_csv(app_data_dir: &Path, devices: &[SadpDevice]) -> Result<String, String> {
    let dir = app_data_dir.join("handover");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let stamp = Local::now().format("%Y%m%d_%H%M%S");
    let path = dir.join(format!("SADP_Devices_{stamp}.csv"));

    let mut csv = String::from("\u{FEFF}STT,Giao thức,Hãng,Model,IPv4,Subnet Mask,Gateway,Cổng HTTP,Cổng Lệnh,MAC,Serial,Firmware,DHCP,Trạng thái\r\n");
    for (i, d) in devices.iter().enumerate() {
        csv.push_str(&format!(
            "{},{},{},\"{}\",{},{},{},{},{},{},\"{}\",\"{}\",{},{}\r\n",
            i + 1,
            d.protocol,
            d.brand,
            d.model.replace('"', "'"),
            d.ip,
            d.subnet_mask,
            d.gateway,
            d.http_port,
            d.command_port,
            d.mac,
            d.serial.replace('"', "'"),
            d.firmware.replace('"', "'"),
            if d.dhcp { "Bật" } else { "Tĩnh" },
            if d.activated { "Active" } else { "Inactive" },
        ));
    }
    std::fs::write(&path, csv).map_err(|e| e.to_string())?;
    platform::open_folder(&dir);
    Ok(path.to_string_lossy().to_string())
}

async fn send_digest_http(
    method: &str,
    url: &str,
    path: &str,
    user: &str,
    pass: &str,
    body: Option<String>,
) -> Result<bool, String> {
    let client = reqwest::Client::builder()
        .danger_accept_invalid_certs(true)
        .timeout(Duration::from_secs(4))
        .build()
        .map_err(|e| e.to_string())?;

    let build = |auth: Option<String>| {
        let mut rb = match method {
            "PUT" => client.put(url),
            "POST" => client.post(url),
            _ => client.get(url),
        };
        if let Some(ref b) = body {
            rb = rb.header("Content-Type", "application/xml").body(b.clone());
        }
        if let Some(a) = auth {
            rb = rb.header("Authorization", a);
        }
        rb
    };

    let Ok(r1) = build(None).send().await else {
        return Ok(false);
    };
    if r1.status().is_success() {
        return Ok(true);
    }
    if r1.status().as_u16() == 401 {
        let hdr = r1
            .headers()
            .get("www-authenticate")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        if !hdr.is_empty() {
            let auth = drivers::digest::build_digest_header(method, path, user, pass, hdr);
            if let Ok(r2) = build(Some(auth)).send().await {
                return Ok(r2.status().is_success());
            }
        }
    }
    Ok(false)
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_tag_plain_and_namespaced() {
        let xml = "<ProbeMatch><IPv4Address>192.168.1.64</IPv4Address><MAC>aa-bb</MAC></ProbeMatch>";
        assert_eq!(extract_tag(xml, "IPv4Address").as_deref(), Some("192.168.1.64"));
        assert_eq!(extract_tag(xml, "MAC").as_deref(), Some("aa-bb"));
        let ns = "<d:ProbeMatch><d:XAddrs>http://192.168.1.64/onvif</d:XAddrs></d:ProbeMatch>";
        assert_eq!(
            extract_tag(ns, "XAddrs").as_deref(),
            Some("http://192.168.1.64/onvif")
        );
        assert_eq!(extract_tag(xml, "Missing"), None);
        assert_eq!(extract_tag("<A>  </A>", "A"), None);
    }

    #[test]
    fn same_slash24_detection() {
        let locals = vec!["192.168.1.10".to_string()];
        assert!(is_same_slash24("192.168.1.64", &locals));
        assert!(!is_same_slash24("192.168.2.64", &locals));
        assert!(is_same_slash24("192.168.2.64", &[]));
        assert!(is_same_slash24("not-an-ip", &locals));
    }

    #[test]
    fn dhip_packet_header_and_length() {
        let pkt = build_dhip_packet(b"{\"method\":\"x\"}");
        assert_eq!(&pkt[0..8], &[0x20, 0, 0, 0, b'D', b'H', b'I', b'P']);
        let len = u32::from_le_bytes(pkt[16..20].try_into().unwrap());
        assert_eq!(len as usize, 14);
        assert_eq!(&pkt[32..], b"{\"method\":\"x\"}");
    }

    #[test]
    fn xml_escape_covers_specials() {
        assert_eq!(xml_escape("a<b>&\"'"), "a&lt;b&gt;&amp;&quot;&apos;");
    }
}
