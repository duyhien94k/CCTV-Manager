//! Field Technician Toolkit backend (cross-platform):
//! - Parallel CCTV Port Scanner & Vendor Fingerprinting
//! - Fast LAN Subnet Range Scanner (finds devices even with ONVIF discovery disabled)
//! - ICMP/TCP Ping Latency & Packet-Loss Tester (detects faulty cables / weak Wi-Fi)
//! - Shared NVR Quick Actions (Sync Time / Reboot / Check) & PoE Port Reset
//! - Printable A4 Site Handover & Acceptance Report (HTML -> Print/PDF)

use crate::db::Database;
use crate::drivers;
use crate::models::{Camera, NvrDevice, PoeSwitchDevice};
use crate::onvif;
use crate::platform;
use chrono::Local;
use serde::{Deserialize, Serialize};
use std::net::ToSocketAddrs;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PortCheckResult {
    pub port: u16,
    pub service: String,
    pub open: bool,
    pub latency_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PortScanReport {
    pub host: String,
    pub open_count: usize,
    pub guessed_vendor: String,
    pub ports: Vec<PortCheckResult>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubnetHostHit {
    pub ip: String,
    pub open_ports: Vec<u16>,
    pub guessed_type: String,
    pub latency_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PingTestResult {
    pub host: String,
    pub sent: u8,
    pub received: u8,
    pub loss_percent: f32,
    pub min_ms: f64,
    pub avg_ms: f64,
    pub max_ms: f64,
    pub quality: String,
    pub method: String,
    pub samples: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HandoverChecklistItem {
    pub label: String,
    pub checked: bool,
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HandoverReportRequest {
    pub site_name: String,
    pub customer_name: String,
    pub customer_phone: String,
    pub address: String,
    pub technician_name: String,
    pub technician_phone: String,
    pub warranty_months: u16,
    pub notes: String,
    pub checklist: Vec<HandoverChecklistItem>,
}

const CCTV_PORTS: &[(u16, &str)] = &[
    (80, "HTTP Web / ONVIF"),
    (443, "HTTPS Web quản trị"),
    (554, "RTSP Video Stream"),
    (8000, "Hikvision / EZVIZ SDK"),
    (37777, "Dahua / KBVision / IMOU TCP"),
    (34567, "XMeye / NetSurveillance DVRIP"),
    (8899, "ONVIF (China / IPC)"),
    (8080, "HTTP Alt / ONVIF"),
    (1935, "RTMP Live"),
    (22, "SSH Quản trị"),
    (23, "Telnet"),
];

async fn probe_tcp_latency(host: String, port: u16, timeout_ms: u64) -> (bool, u64) {
    tokio::task::spawn_blocking(move || {
        let start = Instant::now();
        let addr_str = format!("{host}:{port}");
        let Ok(mut addrs) = addr_str.to_socket_addrs() else {
            return (false, 0);
        };
        let Some(sock) = addrs.next() else {
            return (false, 0);
        };
        match std::net::TcpStream::connect_timeout(&sock, Duration::from_millis(timeout_ms)) {
            Ok(_) => (true, start.elapsed().as_millis().max(1) as u64),
            Err(_) => (false, 0),
        }
    })
    .await
    .unwrap_or((false, 0))
}

pub fn guess_vendor_from_ports(open_ports: &[u16]) -> String {
    let has = |p: u16| open_ports.contains(&p);
    if has(8000) {
        "Hikvision / HiLook / EZVIZ (cổng 8000)".to_string()
    } else if has(37777) {
        "Dahua / KBVision / IMOU (cổng 37777)".to_string()
    } else if has(34567) {
        "XMeye / iCSee / DVRIP (cổng 34567)".to_string()
    } else if has(554) && has(8899) {
        "Camera IP ONVIF phổ thông (554 + 8899)".to_string()
    } else if has(554) {
        "Camera IP / NVR chuẩn RTSP (cổng 554)".to_string()
    } else if has(80) || has(443) || has(22) {
        "Thiết bị mạng / Switch PoE / Router (Web/SSH)".to_string()
    } else {
        "Không phát hiện dịch vụ CCTV chuẩn".to_string()
    }
}

/// Scans standard CCTV & network management ports in parallel on a target host/IP.
pub async fn scan_cctv_ports(host: String) -> Result<PortScanReport, String> {
    let target = host.trim().to_string();
    if target.is_empty() {
        return Err("Vui lòng nhập địa chỉ IP hoặc tên miền cần quét.".to_string());
    }

    let mut handles = Vec::new();
    for &(port, svc) in CCTV_PORTS {
        let h = target.clone();
        handles.push(tokio::spawn(async move {
            let (open, latency_ms) = probe_tcp_latency(h, port, 900).await;
            PortCheckResult {
                port,
                service: svc.to_string(),
                open,
                latency_ms,
            }
        }));
    }

    let mut ports = Vec::new();
    for h in handles {
        if let Ok(r) = h.await {
            ports.push(r);
        }
    }
    let open_list: Vec<u16> = ports.iter().filter(|p| p.open).map(|p| p.port).collect();
    let guessed_vendor = guess_vendor_from_ports(&open_list);

    Ok(PortScanReport {
        host: target,
        open_count: open_list.len(),
        guessed_vendor,
        ports,
    })
}

/// Scans a LAN /24 IP range (e.g. `192.168.1`, 1..=254) for cameras, NVRs, and PoE switches.
pub async fn scan_ip_range_quick(
    subnet_prefix: String,
    start_octet: u8,
    end_octet: u8,
) -> Result<Vec<SubnetHostHit>, String> {
    let prefix = subnet_prefix.trim().trim_end_matches('.').to_string();
    let parts: Vec<&str> = prefix.split('.').collect();
    if parts.len() != 3 || parts.iter().any(|p| p.parse::<u8>().is_err()) {
        return Err("Dải mạng phải có dạng 3 số đầu, ví dụ: 192.168.1 hoặc 10.10.0".to_string());
    }
    let lo = start_octet.max(1);
    let hi = end_octet.min(254);
    if lo > hi {
        return Err("IP bắt đầu phải nhỏ hơn hoặc bằng IP kết thúc.".to_string());
    }

    let probe_ports: [u16; 6] = [80, 554, 8000, 37777, 34567, 8899];
    let sem = std::sync::Arc::new(tokio::sync::Semaphore::new(48));
    let mut handles = Vec::new();

    for last in lo..=hi {
        let ip = format!("{prefix}.{last}");
        let sem_c = sem.clone();
        handles.push(tokio::spawn(async move {
            let _permit = sem_c.acquire().await.ok()?;
            let mut open_ports = Vec::new();
            let mut best_lat = u64::MAX;
            for p in probe_ports {
                let (ok, lat) = probe_tcp_latency(ip.clone(), p, 320).await;
                if ok {
                    open_ports.push(p);
                    if lat < best_lat {
                        best_lat = lat;
                    }
                }
            }
            if open_ports.is_empty() {
                None
            } else {
                let guessed_type = guess_vendor_from_ports(&open_ports);
                Some(SubnetHostHit {
                    ip,
                    open_ports,
                    guessed_type,
                    latency_ms: if best_lat == u64::MAX { 1 } else { best_lat },
                })
            }
        }));
    }

    let mut hits = Vec::new();
    for h in handles {
        if let Ok(Some(hit)) = h.await {
            hits.push(hit);
        }
    }
    Ok(hits)
}

/// Runs ICMP ping test (falling back to TCP RTT if ICMP blocked) to check cable/Wi-Fi stability.
pub async fn ping_host_stats(host: String, count: u8) -> Result<PingTestResult, String> {
    let target = host.trim().to_string();
    if target.is_empty()
        || !target
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == ':')
    {
        return Err("Địa chỉ IP / Hostname không hợp lệ.".to_string());
    }
    let cnt = count.clamp(1, 20);

    let target_c = target.clone();
    let icmp_out = tokio::task::spawn_blocking(move || {
        let mut cmd = Command::new("ping");
        #[cfg(target_os = "windows")]
        {
            cmd.args(["-n", &cnt.to_string(), "-w", "1000", &target_c]);
        }
        #[cfg(not(target_os = "windows"))]
        {
            cmd.args(["-c", &cnt.to_string(), "-W", "1", &target_c]);
        }
        platform::apply_no_window(&mut cmd);
        cmd.output().ok().map(|o| String::from_utf8_lossy(&o.stdout).to_string())
    })
    .await
    .unwrap_or(None);

    let mut rtts: Vec<f64> = Vec::new();
    let mut samples: Vec<String> = Vec::new();

    if let Some(out) = icmp_out {
        for line in out.lines() {
            let l = line.trim();
            if l.is_empty() {
                continue;
            }
            let lower = l.to_lowercase();
            // Parse Windows/Linux/macOS RTT samples (`time=3ms`, `time<1ms`, `time=1.42 ms`)
            if let Some(pos) = lower.find("time=").or_else(|| lower.find("time<")) {
                let is_lt = lower[pos..].starts_with("time<");
                let rest = &lower[pos + 5..];
                let num_str: String = rest
                    .chars()
                    .take_while(|c| c.is_ascii_digit() || *c == '.')
                    .collect();
                if let Ok(v) = num_str.parse::<f64>() {
                    let ms = if is_lt { 0.5 } else { v };
                    rtts.push(ms);
                    samples.push(format!("Gói #{}: {:.1} ms (ICMP)", rtts.len(), ms));
                }
            } else if lower.contains("timed out")
                || lower.contains("unreachable")
                || lower.contains("100% packet loss")
            {
                samples.push(format!("Rớt gói: {l}"));
            }
        }
    }

    let mut method = "ICMP Ping".to_string();
    // Fallback to TCP latency test if ICMP produced 0 replies (some cameras/firewalls block ICMP)
    if rtts.is_empty() {
        for probe_p in [80u16, 554, 8000, 37777, 443] {
            let (ok, _) = probe_tcp_latency(target.clone(), probe_p, 600).await;
            if ok {
                method = format!("TCP Ping (cổng {probe_p})");
                samples.clear();
                for i in 1..=cnt {
                    let (hit, lat) = probe_tcp_latency(target.clone(), probe_p, 1000).await;
                    if hit {
                        rtts.push(lat as f64);
                        samples.push(format!("Gói #{i}: {lat} ms (TCP:{probe_p})"));
                    } else {
                        samples.push(format!("Gói #{i}: Timeout"));
                    }
                    tokio::time::sleep(Duration::from_millis(120)).await;
                }
                break;
            }
        }
    }

    let received = rtts.len().min(cnt as usize) as u8;
    let loss_percent = if cnt > 0 {
        ((cnt.saturating_sub(received)) as f32 / cnt as f32) * 100.0
    } else {
        100.0
    };
    let (min_ms, avg_ms, max_ms) = if rtts.is_empty() {
        (0.0, 0.0, 0.0)
    } else {
        let min = rtts.iter().cloned().fold(f64::INFINITY, f64::min);
        let max = rtts.iter().cloned().fold(0.0_f64, f64::max);
        let avg = rtts.iter().sum::<f64>() / rtts.len() as f64;
        (min, avg, max)
    };

    let quality = if received == 0 {
        "Mất kết nối (Offline / Sai IP / Đứt cáp)"
    } else if loss_percent > 5.0 || avg_ms > 120.0 {
        "Chập chờn / Rớt gói (Kiểm tra bấm đầu RJ45 hoặc sóng Wi-Fi)"
    } else if avg_ms > 40.0 {
        "Trung bình (Độ trễ hơi cao)"
    } else {
        "Tốt — Mạng ổn định"
    }
    .to_string();

    Ok(PingTestResult {
        host: target,
        sent: cnt,
        received,
        loss_percent,
        min_ms: (min_ms * 10.0).round() / 10.0,
        avg_ms: (avg_ms * 10.0).round() / 10.0,
        max_ms: (max_ms * 10.0).round() / 10.0,
        quality,
        method,
        samples,
    })
}

/// Shared PoE port power-cycle helper (used by both Tauri desktop & Mobile PWA).
pub async fn reboot_poe_port_shared(
    db: &Database,
    switch_id: &str,
    port_no: u16,
) -> Result<String, String> {
    let list: Vec<PoeSwitchDevice> = db.get_kv("poe_switches");
    let sw = list
        .into_iter()
        .find(|x| x.id == switch_id)
        .ok_or_else(|| "Không tìm thấy Switch PoE".to_string())?;

    let scheme = if sw.use_https { "https" } else { "http" };
    let brand_l = sw.brand.to_lowercase();
    let client = reqwest::Client::builder()
        .danger_accept_invalid_certs(true)
        .timeout(Duration::from_secs(4))
        .build()
        .map_err(|e| e.to_string())?;

    let model_l = sw.model.to_lowercase();
    if brand_l.contains("dahua") || brand_l.contains("kb") || model_l.contains("cs4") || model_l.contains("dh-cs") {
        match drivers::dahua_ts_switch::power_cycle_poe_port(
            &sw.ip,
            sw.http_port,
            sw.use_https,
            &sw.username,
            &sw.password,
            port_no,
            2500,
        )
        .await
        {
            Ok(msg) => return Ok(msg),
            Err(e) if e != "NOT_TSP_SWITCH" => return Err(e),
            Err(_) => {} // Fall through to classic Dahua CGI below
        }
    }

    let candidates: Vec<(&str, String)> = if brand_l.contains("hik") {
        vec![
            ("PUT", format!("/ISAPI/ContentMgmt/PoE/ports/{port_no}/reboot")),
            ("POST", format!("/ISAPI/System/PoE/ports/{port_no}/reset")),
        ]
    } else if brand_l.contains("dahua") || brand_l.contains("kb") {
        vec![
            ("GET", format!("/cgi-bin/poe.cgi?action=resetPort&port={port_no}")),
            ("GET", format!("/cgi-bin/magicBox.cgi?action=resetPoEPort&channel={port_no}")),
        ]
    } else {
        Vec::new()
    };

    for (method, path) in candidates {
        let url = format!("{scheme}://{}:{}{path}", sw.ip, sw.http_port);
        let req_builder = match method {
            "PUT" => client.put(&url),
            "POST" => client.post(&url),
            _ => client.get(&url),
        };
        if let Ok(r1) = req_builder.send().await {
            if r1.status().is_success() {
                return Ok(format!(
                    "Đã gửi lệnh khởi động lại nguồn PoE cổng #{port_no} trên {} ({})",
                    sw.name, sw.ip
                ));
            }
            if r1.status().as_u16() == 401 && !sw.username.is_empty() {
                let hdr = r1
                    .headers()
                    .get("www-authenticate")
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("");
                if !hdr.is_empty() {
                    let auth = drivers::digest::build_digest_header(
                        method,
                        &path,
                        &sw.username,
                        &sw.password,
                        hdr,
                    );
                    let req2 = match method {
                        "PUT" => client.put(&url),
                        "POST" => client.post(&url),
                        _ => client.get(&url),
                    };
                    if let Ok(r2) = req2.header("Authorization", auth).send().await {
                        if r2.status().is_success() {
                            return Ok(format!(
                                "Đã gửi lệnh khởi động lại nguồn PoE cổng #{port_no} trên {} ({})",
                                sw.name, sw.ip
                            ));
                        }
                    }
                }
            }
        }
    }

    // SNMPv2c (RFC 3621 POWER-ETHERNET-MIB) fallback when community is configured
    if !sw.snmp_community.trim().is_empty() {
        match drivers::snmp::snmp_power_cycle_port(
            &sw.ip,
            sw.snmp_port,
            &sw.snmp_community,
            port_no,
            2500,
        )
        .await
        {
            Ok(msg) => return Ok(msg),
            Err(e) => {
                return Err(format!(
                    "Không reset được cổng PoE #{port_no} trên {} ({}) — HTTP/TSP lỗi và SNMP lỗi: {e}",
                    sw.name, sw.ip
                ));
            }
        }
    }

    Err(format!(
        "Không reset được cổng PoE #{port_no} trên {} ({}) — kiểm tra tài khoản/mật khẩu, cấu hình SNMP community hoặc mở Web Switch để thao tác trực tiếp.",
        sw.name, sw.ip
    ))
}

/// Shared NVR quick action helper (check / sync_time / reboot without needing IE).
pub async fn nvr_quick_action_shared(
    db: &Database,
    nvr_id: &str,
    action: &str,
) -> Result<String, String> {
    let nvrs = db.list_nvrs().unwrap_or_default();
    let mut nvr = nvrs
        .into_iter()
        .find(|n| n.id == nvr_id)
        .ok_or_else(|| "Không tìm thấy đầu thu NVR/DVR".to_string())?;

    let host = nvr.host.clone();
    let http_port = nvr.http_port.max(80);
    let rtsp_port = nvr.rtsp_port.max(554);

    if action == "check" {
        let h1 = host.clone();
        let h2 = host.clone();
        let http_ok = tokio::task::spawn_blocking(move || onvif::check_tcp_port(&h1, http_port, 900))
            .await
            .unwrap_or(false);
        let rtsp_ok = tokio::task::spawn_blocking(move || onvif::check_tcp_port(&h2, rtsp_port, 900))
            .await
            .unwrap_or(false);
        let online = http_ok || rtsp_ok;
        nvr.status = if online { "online" } else { "offline" }.to_string();
        let _ = db.upsert_nvr(&nvr);
        return Ok(format!(
            "Đầu thu {} ({}): HTTP:{} {} · RTSP:{} {}",
            nvr.name,
            nvr.host,
            http_port,
            if http_ok { "Online" } else { "Đóng" },
            rtsp_port,
            if rtsp_ok { "Online" } else { "Đóng" }
        ));
    }

    let brand_l = nvr.brand.to_lowercase();
    let client = reqwest::Client::builder()
        .danger_accept_invalid_certs(true)
        .timeout(Duration::from_secs(5))
        .build()
        .map_err(|e| e.to_string())?;

    let now_local = Local::now();
    let isapi_time_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><Time version="2.0" xmlns="http://www.hikvision.com/ver20/XMLSchema"><timeMode>manual</timeMode><localTime>{}</localTime></Time>"#,
        now_local.format("%Y-%m-%dT%H:%M:%S%:z")
    );
    let dahua_time = now_local.format("%Y-%m-%d%%20%H:%M:%S").to_string();

    let candidates: Vec<(&str, String, Option<String>)> = match action {
        "sync_time" => {
            if brand_l.contains("hik") || brand_l.contains("ezviz") {
                vec![("PUT", "/ISAPI/System/time".to_string(), Some(isapi_time_xml))]
            } else if brand_l.contains("dahua") || brand_l.contains("kb") || brand_l.contains("imou")
            {
                vec![(
                    "GET",
                    format!("/cgi-bin/global.cgi?action=setCurrentTime&time={dahua_time}"),
                    None,
                )]
            } else {
                vec![
                    ("PUT", "/ISAPI/System/time".to_string(), Some(isapi_time_xml)),
                    (
                        "GET",
                        format!("/cgi-bin/global.cgi?action=setCurrentTime&time={dahua_time}"),
                        None,
                    ),
                ]
            }
        }
        "reboot" => {
            if brand_l.contains("hik") || brand_l.contains("ezviz") {
                vec![("PUT", "/ISAPI/System/reboot".to_string(), None)]
            } else if brand_l.contains("dahua") || brand_l.contains("kb") || brand_l.contains("imou")
            {
                vec![("GET", "/cgi-bin/magicBox.cgi?action=reboot".to_string(), None)]
            } else {
                vec![
                    ("PUT", "/ISAPI/System/reboot".to_string(), None),
                    ("GET", "/cgi-bin/magicBox.cgi?action=reboot".to_string(), None),
                ]
            }
        }
        _ => return Err("Hành động đầu thu không hợp lệ".to_string()),
    };

    for (method, path, body) in candidates {
        let url = format!("http://{}:{}{path}", nvr.host, http_port);
        let build_req = |auth: Option<String>| {
            let mut rb = match method {
                "PUT" => client.put(&url),
                "POST" => client.post(&url),
                _ => client.get(&url),
            };
            if let Some(ref b) = body {
                rb = rb.header("Content-Type", "application/xml").body(b.clone());
            }
            if let Some(a) = auth {
                rb = rb.header("Authorization", a);
            }
            rb
        };

        if let Ok(r1) = build_req(None).send().await {
            if r1.status().is_success() {
                return Ok(if action == "sync_time" {
                    format!(
                        "Đã đồng bộ giờ ({}) cho đầu thu {} (không cần IE)!",
                        now_local.format("%H:%M:%S %d/%m/%Y"),
                        nvr.name
                    )
                } else {
                    format!("Đã gửi lệnh khởi động lại đầu thu {}!", nvr.name)
                });
            }
            if r1.status().as_u16() == 401 && !nvr.username.is_empty() {
                let hdr = r1
                    .headers()
                    .get("www-authenticate")
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("");
                if !hdr.is_empty() {
                    let auth = drivers::digest::build_digest_header(
                        method,
                        &path,
                        &nvr.username,
                        &nvr.password,
                        hdr,
                    );
                    if let Ok(r2) = build_req(Some(auth)).send().await {
                        if r2.status().is_success() {
                            return Ok(if action == "sync_time" {
                                format!(
                                    "Đã đồng bộ giờ ({}) cho đầu thu {} (không cần IE)!",
                                    now_local.format("%H:%M:%S %d/%m/%Y"),
                                    nvr.name
                                )
                            } else {
                                format!("Đã gửi lệnh khởi động lại đầu thu {}!", nvr.name)
                            });
                        }
                    }
                }
            }
        }
    }

    Err(format!(
        "Đầu thu {} không phản hồi API chuẩn ISAPI/CGI — hãy bấm 'Mở IE (ActiveX)' trên máy tính để cấu hình trực tiếp.",
        nvr.name
    ))
}

fn esc_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Generates a clean printable A4 Site Handover & Acceptance HTML report and opens it in browser.
pub fn export_site_handover_html(
    app_data_dir: &Path,
    req: &HandoverReportRequest,
    cameras: &[Camera],
    nvrs: &[NvrDevice],
    switches: &[PoeSwitchDevice],
) -> Result<String, String> {
    let dir = app_data_dir.join("handover");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let stamp = Local::now().format("%Y%m%d_%H%M%S").to_string();
    let date_vn = Local::now().format("%d/%m/%Y %H:%M").to_string();
    let file_path = dir.join(format!("BienBan_BanGiao_{stamp}.html"));

    let mut cam_rows = String::new();
    for (i, c) in cameras.iter().enumerate() {
        cam_rows.push_str(&format!(
            "<tr><td>{}</td><td><b>{}</b></td><td>{} {}</td><td><code>{}:{}</code></td><td>{}</td><td>{}</td><td>{}</td></tr>",
            i + 1,
            esc_html(&c.name),
            esc_html(&c.brand),
            esc_html(&c.model),
            esc_html(&c.ip),
            c.port,
            esc_html(if c.group_name.is_empty() { "-" } else { &c.group_name }),
            if c.stream_profile == "main" { "HD" } else { "SD" },
            if c.status == "online" { "<span class='ok'>Online</span>" } else { "<span class='warn'>Offline</span>" },
        ));
    }
    if cam_rows.is_empty() {
        cam_rows.push_str("<tr><td colspan='7' style='text-align:center;color:#64748b'>Chưa có camera trong danh sách</td></tr>");
    }

    let mut nvr_rows = String::new();
    for (i, n) in nvrs.iter().enumerate() {
        nvr_rows.push_str(&format!(
            "<tr><td>{}</td><td><b>{}</b></td><td>{}</td><td><code>{}:{}</code> / RTSP {}</td><td>{} kênh</td><td>{}</td></tr>",
            i + 1,
            esc_html(&n.name),
            esc_html(&n.brand),
            esc_html(&n.host),
            n.http_port,
            n.rtsp_port,
            n.channel_count,
            if n.status == "online" { "<span class='ok'>Online</span>" } else { "<span class='warn'>Chưa xác nhận</span>" },
        ));
    }
    if nvr_rows.is_empty() {
        nvr_rows.push_str("<tr><td colspan='6' style='text-align:center;color:#64748b'>Không sử dụng đầu thu NVR/DVR</td></tr>");
    }

    let mut sw_rows = String::new();
    for (i, sw) in switches.iter().enumerate() {
        let mut port_list: Vec<(u16, String)> = sw
            .port_notes
            .iter()
            .filter(|(_, v)| !v.trim().is_empty())
            .filter_map(|(k, v)| k.parse::<u16>().ok().map(|n| (n, v.clone())))
            .collect();
        port_list.sort_by_key(|(n, _)| *n);
        let port_map = if port_list.is_empty() {
            "Chưa ghi chú sơ đồ cổng".to_string()
        } else {
            port_list
                .iter()
                .map(|(n, v)| format!("<b>P{n}:</b> {}", esc_html(v)))
                .collect::<Vec<_>>()
                .join(" · ")
        };
        sw_rows.push_str(&format!(
            "<tr><td>{}</td><td><b>{}</b> ({} {})</td><td><code>{}:{}</code></td><td>{} cổng · {}W</td><td>{}</td><td>{}</td></tr>",
            i + 1,
            esc_html(&sw.name),
            esc_html(&sw.brand),
            esc_html(&sw.model),
            esc_html(&sw.ip),
            sw.http_port,
            sw.total_ports,
            sw.poe_budget_w,
            esc_html(if sw.location.is_empty() { "-" } else { &sw.location }),
            port_map,
        ));
    }
    if sw_rows.is_empty() {
        sw_rows.push_str("<tr><td colspan='6' style='text-align:center;color:#64748b'>Không sử dụng Switch PoE quản trị</td></tr>");
    }

    let mut chk_rows = String::new();
    for (i, item) in req.checklist.iter().enumerate() {
        chk_rows.push_str(&format!(
            "<tr><td>{}</td><td>{}</td><td style='text-align:center'>{}</td><td>{}</td></tr>",
            i + 1,
            esc_html(&item.label),
            if item.checked { "<b class='ok'>✓ Đạt</b>" } else { "<span class='warn'>☐ Chưa</span>" },
            esc_html(if item.note.is_empty() { "-" } else { &item.note }),
        ));
    }

    let html = format!(
        r#"<!DOCTYPE html>
<html lang="vi">
<head>
<meta charset="utf-8"/>
<title>Biên Bản Bàn Giao Hệ Thống Camera - {site}</title>
<style>
  body {{ font-family: "Segoe UI", Arial, sans-serif; color: #0f172a; margin: 0; padding: 24px; background: #f8fafc; }}
  .sheet {{ max-width: 960px; margin: 0 auto; background: #fff; padding: 28px 34px; border-radius: 12px; box-shadow: 0 4px 20px rgba(15,23,42,.08); }}
  .toolbar {{ display: flex; justify-content: flex-end; gap: 10px; margin-bottom: 16px; }}
  .btn {{ background: #2563eb; color: #fff; border: 0; padding: 9px 16px; border-radius: 8px; font-weight: 600; cursor: pointer; }}
  h1 {{ margin: 0 0 6px; font-size: 20px; text-align: center; color: #1e3a8a; text-transform: uppercase; }}
  .sub {{ text-align: center; font-size: 12px; color: #64748b; margin-bottom: 20px; }}
  .meta {{ display: grid; grid-template-columns: 1fr 1fr; gap: 8px 24px; background: #f1f5f9; padding: 14px 16px; border-radius: 8px; font-size: 13px; margin-bottom: 20px; }}
  h2 {{ font-size: 14px; margin: 18px 0 8px; color: #0f172a; border-left: 4px solid #2563eb; padding-left: 8px; }}
  table {{ width: 100%; border-collapse: collapse; font-size: 12px; margin-bottom: 12px; }}
  th, td {{ border: 1px solid #cbd5e1; padding: 6px 8px; text-align: left; vertical-align: top; }}
  th {{ background: #e2e8f0; font-weight: 700; }}
  code {{ background: #f1f5f9; padding: 1px 4px; border-radius: 4px; font-size: 11px; }}
  .ok {{ color: #047857; font-weight: 700; }}
  .warn {{ color: #b45309; font-weight: 600; }}
  .notes {{ background: #fffbeb; border: 1px solid #fde68a; border-radius: 8px; padding: 10px 14px; font-size: 12.5px; white-space: pre-wrap; }}
  .sign {{ display: grid; grid-template-columns: 1fr 1fr; gap: 40px; margin-top: 34px; text-align: center; font-size: 13px; }}
  .sign .space {{ height: 74px; }}
  @media print {{ body {{ background: #fff; padding: 0; }} .sheet {{ box-shadow: none; padding: 0; }} .toolbar {{ display: none; }} }}
</style>
</head>
<body>
<div class="sheet">
  <div class="toolbar"><button class="btn" onclick="window.print()">In / Lưu PDF Biên bản</button></div>
  <h1>Biên Bản Nghiệm Thu &amp; Bàn Giao Hệ Thống Camera Giám Sát</h1>
  <div class="sub">Ngày lập: {date_vn} · Tạo bởi CCTV Manager Field Toolkit</div>
  <div class="meta">
    <div><b>Tên công trình:</b> {site}</div>
    <div><b>Bảo hành hệ thống:</b> {warranty} tháng</div>
    <div><b>Khách hàng / Đại diện:</b> {cust}</div>
    <div><b>SĐT Khách hàng:</b> {cust_phone}</div>
    <div><b>Địa chỉ lắp đặt:</b> {addr}</div>
    <div><b>Kỹ thuật viên thi công:</b> {tech} ({tech_phone})</div>
  </div>
  <h2>1. Danh sách Camera đã lắp đặt ({cam_count} thiết bị)</h2>
  <table><thead><tr><th>#</th><th>Tên Camera</th><th>Hãng / Model</th><th>Địa chỉ IP</th><th>Khu vực</th><th>Luồng</th><th>Trạng thái</th></tr></thead><tbody>{cam_rows}</tbody></table>
  <h2>2. Đầu thu NVR / DVR ({nvr_count} thiết bị)</h2>
  <table><thead><tr><th>#</th><th>Tên Đầu thu</th><th>Hãng</th><th>IP / Cổng</th><th>Số kênh</th><th>Trạng thái</th></tr></thead><tbody>{nvr_rows}</tbody></table>
  <h2>3. Switch PoE &amp; Sơ đồ đấu nối cổng ({sw_count} thiết bị)</h2>
  <table><thead><tr><th>#</th><th>Switch PoE</th><th>IP Quản trị</th><th>Thông số</th><th>Vị trí</th><th>Sơ đồ cổng PoE</th></tr></thead><tbody>{sw_rows}</tbody></table>
  <h2>4. Danh mục Kiểm tra Nghiệm thu Kỹ thuật</h2>
  <table><thead><tr><th>#</th><th>Hạng mục kiểm tra</th><th>Kết quả</th><th>Ghi chú</th></tr></thead><tbody>{chk_rows}</tbody></table>
  <h2>5. Ghi chú bàn giao &amp; Hướng dẫn bảo trì</h2>
  <div class="notes">{notes}</div>
  <div class="sign">
    <div><b>ĐẠI DIỆN ĐƠN VỊ THI CÔNG</b><div class="space"></div><div>{tech}</div></div>
    <div><b>ĐẠI DIỆN KHÁCH HÀNG NGHIỆM THU</b><div class="space"></div><div>{cust}</div></div>
  </div>
</div>
</body>
</html>"#,
        site = esc_html(if req.site_name.is_empty() { "Công trình Camera" } else { &req.site_name }),
        date_vn = esc_html(&date_vn),
        warranty = req.warranty_months,
        cust = esc_html(if req.customer_name.is_empty() { ".........................." } else { &req.customer_name }),
        cust_phone = esc_html(if req.customer_phone.is_empty() { "-" } else { &req.customer_phone }),
        addr = esc_html(if req.address.is_empty() { "-" } else { &req.address }),
        tech = esc_html(if req.technician_name.is_empty() { ".........................." } else { &req.technician_name }),
        tech_phone = esc_html(if req.technician_phone.is_empty() { "-" } else { &req.technician_phone }),
        cam_count = cameras.len(),
        nvr_count = nvrs.len(),
        sw_count = switches.len(),
        cam_rows = cam_rows,
        nvr_rows = nvr_rows,
        sw_rows = sw_rows,
        chk_rows = chk_rows,
        notes = esc_html(if req.notes.is_empty() {
            "Hệ thống đã được kiểm tra kết nối LAN/WAN, đồng bộ thời gian, ghi hình và xem lại ổn định. Khách hàng đã nhận bàn giao tài khoản quản trị."
        } else {
            &req.notes
        }),
    );

    std::fs::write(&file_path, html).map_err(|e| format!("Không ghi được file biên bản: {e}"))?;
    let path_str = file_path.to_string_lossy().to_string();
    let _ = platform::open_url(&path_str);
    Ok(path_str)
}

pub fn record_audit_shared(db: &Database, action: &str, target: &str, ok: bool, detail: &str) {
    let mut logs: Vec<serde_json::Value> = db.get_kv("audit_logs");
    logs.insert(
        0,
        serde_json::json!({
            "ts": Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
            "action": action,
            "target": target,
            "ok": ok,
            "detail": detail.chars().take(160).collect::<String>(),
        }),
    );
    if logs.len() > 200 {
        logs.truncate(200);
    }
    let _ = db.set_kv("audit_logs", &logs);
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WatchdogRuntimeState {
    pub consec_fails: u32,
    pub last_reboot_epoch: u64,
    pub reboots_recent: Vec<u64>,
    pub last_check_ts: String,
    pub last_status: String,
}

static WATCHDOG_STATE: std::sync::OnceLock<
    std::sync::Mutex<std::collections::HashMap<String, WatchdogRuntimeState>>,
> = std::sync::OnceLock::new();

fn now_epoch_sec() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn get_watchdog_states() -> std::collections::HashMap<String, WatchdogRuntimeState> {
    WATCHDOG_STATE
        .get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default()
}

/// Checks all enabled PoE Auto-Watchdog rules and power-cycles hung ports with cooldown & hourly cap.
pub async fn run_poe_watchdog_tick(db: &Database) -> Vec<serde_json::Value> {
    let rules: Vec<crate::models::PoeWatchdogRule> = db.get_kv("poe_watchdog_rules");
    let mut events = Vec::new();
    let now_ts = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let now_ep = now_epoch_sec();

    for rule in rules.into_iter().filter(|r| r.enabled) {
        let ip = rule.target_ip.trim().to_string();
        if ip.is_empty() || rule.switch_id.trim().is_empty() || rule.switch_port == 0 {
            continue;
        }
        let ip_c = ip.clone();
        let alive = tokio::task::spawn_blocking(move || {
            for p in [554u16, 80, 8000, 37777, 34567] {
                if onvif::check_tcp_port(&ip_c, p, 450) {
                    return true;
                }
            }
            false
        })
        .await
        .unwrap_or(false);

        let should_reboot = {
            let map = WATCHDOG_STATE
                .get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
            let Ok(mut guard) = map.lock() else { continue };
            let st = guard.entry(rule.id.clone()).or_default();
            st.last_check_ts = now_ts.clone();
            st.reboots_recent.retain(|&t| now_ep.saturating_sub(t) < 3600);

            if alive {
                st.consec_fails = 0;
                st.last_status = "online".to_string();
                false
            } else {
                st.consec_fails = st.consec_fails.saturating_add(1);
                let threshold = rule.fail_threshold.max(1);
                let cooldown = rule.cooldown_sec.max(60);
                let max_hr = rule.max_reboots_per_hour.max(1) as usize;
                if st.consec_fails < threshold {
                    st.last_status = format!("miss {}/{}", st.consec_fails, threshold);
                    false
                } else if now_ep.saturating_sub(st.last_reboot_epoch) < cooldown {
                    st.last_status = "cooldown".to_string();
                    false
                } else if st.reboots_recent.len() >= max_hr {
                    st.last_status = "max_reboots_cap (có thể đứt cáp/chết cam)".to_string();
                    false
                } else {
                    st.last_status = "rebooting".to_string();
                    st.last_reboot_epoch = now_ep;
                    st.reboots_recent.push(now_ep);
                    st.consec_fails = 0;
                    true
                }
            }
        };

        if should_reboot {
            let res = reboot_poe_port_shared(db, &rule.switch_id, rule.switch_port).await;
            let ok = res.is_ok();
            let detail = match &res {
                Ok(m) => m.clone(),
                Err(e) => e.clone(),
            };
            record_audit_shared(
                db,
                "poe_watchdog_reboot",
                &format!("{}:P{} ({})", rule.switch_id, rule.switch_port, ip),
                ok,
                &detail,
            );
            events.push(serde_json::json!({
                "rule_id": rule.id,
                "ip": ip,
                "switch_id": rule.switch_id,
                "switch_port": rule.switch_port,
                "ok": ok,
                "detail": detail,
            }));
        }
    }
    events
}

fn parse_device_datetime(raw: &str) -> Option<chrono::NaiveDateTime> {
    let digits: String = raw
        .chars()
        .take_while(|c| c.is_ascii_digit() || matches!(c, '-' | 'T' | ' ' | ':'))
        .collect();
    for fmt in ["%Y-%m-%dT%H:%M:%S", "%Y-%m-%d %H:%M:%S"] {
        if let Ok(dt) = chrono::NaiveDateTime::parse_from_str(digits.trim(), fmt) {
            return Some(dt);
        }
    }
    None
}

/// Checks NVR/DVR clock drift (e.g. dead CMOS battery resetting clock to 1970/2000/2014) and auto-heals via NTP/sync.
pub async fn check_and_heal_nvr_clock(
    db: &Database,
    only_nvr_id: Option<&str>,
) -> Vec<serde_json::Value> {
    let nvrs = db.list_nvrs().unwrap_or_default();
    let now_naive = Local::now().naive_local();
    let mut results = Vec::new();

    for nvr in nvrs {
        if let Some(target) = only_nvr_id {
            if nvr.id != target {
                continue;
            }
        }
        let bl = nvr.brand.to_lowercase();
        let dev_dt_str = if bl.contains("hik") || bl.contains("hilook") || bl.contains("ezviz") {
            drivers::hikvision_isapi::get_time_info(&nvr.host, nvr.http_port, &nvr.username, &nvr.password)
                .await
                .ok()
                .and_then(|v| v["local_time"].as_str().map(|s| s.to_string()))
        } else if bl.contains("xmeye") || bl.contains("dvrip") || bl.contains("icsee") {
            let h = nvr.host.clone();
            let u = nvr.username.clone();
            let p = nvr.password.clone();
            let port = nvr.server_port;
            tokio::task::spawn_blocking(move || drivers::dvrip::get_time_sync(&h, port, &u, &p))
                .await
                .ok()
                .and_then(|r| r.ok())
                .and_then(|v| v["OPTimeQuery"].as_str().map(|s| s.to_string()))
        } else if bl.contains("unv") || bl.contains("uniview") {
            drivers::unv_lapi::get_time_info(&nvr.host, nvr.http_port, &nvr.username, &nvr.password)
                .await
                .ok()
                .and_then(|v| v["Response"]["Data"]["LocalTime"].as_i64())
                .and_then(|ep| chrono::DateTime::from_timestamp(ep, 0).map(|d| d.with_timezone(&Local).format("%Y-%m-%dT%H:%M:%S").to_string()))
        } else {
            drivers::dahua_cgi::get_time_info(&nvr.host, nvr.http_port, &nvr.username, &nvr.password)
                .await
                .ok()
                .and_then(|v| v["local_time"].as_str().map(|s| s.to_string()))
        };

        let Some(raw_time) = dev_dt_str else {
            results.push(serde_json::json!({
                "nvr_id": nvr.id,
                "name": nvr.name,
                "host": nvr.host,
                "checked": false,
                "healed": false,
                "note": "Không đọc được giờ thiết bị"
            }));
            continue;
        };

        let mut needs_heal = false;
        let mut drift_sec: i64 = 0;
        if let Some(dev_dt) = parse_device_datetime(&raw_time) {
            drift_sec = (now_naive - dev_dt).num_seconds().abs();
            let year = chrono::Datelike::year(&dev_dt);
            if year < 2024 || drift_sec > 120 {
                needs_heal = true;
            }
        } else if raw_time.contains("1970") || raw_time.contains("2000") || raw_time.contains("2010") {
            needs_heal = true;
        }

        if needs_heal {
            let sync_res = nvr_quick_action_shared(db, &nvr.id, "sync_time").await;
            let ntp_res = if bl.contains("hik") || bl.contains("hilook") || bl.contains("ezviz") {
                drivers::hikvision_isapi::set_ntp_config(&nvr.host, nvr.http_port, &nvr.username, &nvr.password, "vn.pool.ntp.org", 123, 60, "CST-7:00:00").await
            } else if bl.contains("xmeye") || bl.contains("dvrip") || bl.contains("icsee") {
                let h = nvr.host.clone();
                let u = nvr.username.clone();
                let p = nvr.password.clone();
                let port = nvr.server_port;
                tokio::task::spawn_blocking(move || drivers::dvrip::set_ntp_sync(&h, port, &u, &p, "vn.pool.ntp.org", 123, 60, 22))
                    .await
                    .unwrap_or_else(|e| Err(e.to_string()))
            } else if bl.contains("unv") || bl.contains("uniview") {
                drivers::unv_lapi::set_ntp_config(&nvr.host, nvr.http_port, &nvr.username, &nvr.password, "vn.pool.ntp.org", 123, 60).await
            } else {
                drivers::dahua_cgi::set_ntp_config(&nvr.host, nvr.http_port, &nvr.username, &nvr.password, "vn.pool.ntp.org", 123, 60).await
            };
            let ok = sync_res.is_ok() || ntp_res.is_ok();
            let note = format!("Phát hiện lệch giờ ({raw_time}, drift={drift_sec}s) — tự đồng bộ & bật NTP");
            record_audit_shared(db, "nvr_cmos_heal", &nvr.host, ok, &note);
            results.push(serde_json::json!({
                "nvr_id": nvr.id,
                "name": nvr.name,
                "host": nvr.host,
                "checked": true,
                "device_time": raw_time,
                "drift_sec": drift_sec,
                "healed": ok,
                "note": note,
            }));
        } else {
            results.push(serde_json::json!({
                "nvr_id": nvr.id,
                "name": nvr.name,
                "host": nvr.host,
                "checked": true,
                "device_time": raw_time,
                "drift_sec": drift_sec,
                "healed": false,
                "note": "Đồng hồ chính xác"
            }));
        }
    }
    results
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guess_vendor_from_signature_ports() {
        assert!(guess_vendor_from_ports(&[80, 8000]).contains("Hikvision"));
        assert!(guess_vendor_from_ports(&[37777]).contains("Dahua"));
        assert!(guess_vendor_from_ports(&[34567]).contains("XMeye"));
        assert!(guess_vendor_from_ports(&[554, 8899]).contains("ONVIF"));
        assert!(guess_vendor_from_ports(&[554]).contains("RTSP"));
        assert!(guess_vendor_from_ports(&[]).contains("Không phát hiện"));
    }

    #[test]
    fn parse_device_datetime_formats() {
        assert!(parse_device_datetime("2026-12-21T10:30:00").is_some());
        assert!(parse_device_datetime("2026-12-21 10:30:00").is_some());
        assert!(parse_device_datetime("2026-12-21T10:30:00+07:00").is_some());
        assert!(parse_device_datetime("garbage").is_none());
        assert!(parse_device_datetime("").is_none());
    }

    #[test]
    fn esc_html_covers_specials() {
        assert_eq!(esc_html("<b>\"x\"</b> &"), "&lt;b&gt;&quot;x&quot;&lt;/b&gt; &amp;");
    }
}
