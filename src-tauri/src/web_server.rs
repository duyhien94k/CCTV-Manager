use crate::cloud_quota::CloudQuotaEngine;
use crate::db::Database;
use crate::field_tools;
use crate::media::MediaEngine;
use crate::models::{Camera, PoeSwitchDevice, PtzCommand, WebAppConfig};
use crate::sadp;
use crate::drivers::dispatch_ptz;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::net::UdpSocket;
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::oneshot;

pub struct WebAppHandle {
    pub shutdown_tx: Option<oneshot::Sender<()>>,
    pub running_port: u16,
}

pub fn detect_lan_urls(port: u16) -> Vec<String> {
    let mut urls = vec![format!("http://127.0.0.1:{port}")];
    if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
        if sock.connect("8.8.8.8:80").is_ok() {
            if let Ok(addr) = sock.local_addr() {
                let ip = addr.ip().to_string();
                if ip != "127.0.0.1" && !ip.starts_with("0.") {
                    urls.insert(0, format!("http://{ip}:{port}"));
                }
            }
        }
    }
    urls
}

pub async fn start_webapp_server(
    cfg: WebAppConfig,
    db: Arc<Database>,
    media: Arc<MediaEngine>,
    quota: Arc<CloudQuotaEngine>,
) -> Result<WebAppHandle, String> {
    let addr = format!("0.0.0.0:{}", cfg.port);
    let listener = TcpListener::bind(&addr)
        .await
        .map_err(|e| format!("Không mở được cổng Web App {addr}: {e}"))?;
    let (tx, mut rx) = oneshot::channel::<()>();
    let port = cfg.port;

    tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = &mut rx => {
                    break;
                }
                accepted = listener.accept() => {
                    let Ok((stream, _)) = accepted else { continue; };
                    let cfg_c = cfg.clone();
                    let db_c = db.clone();
                    let media_c = media.clone();
                    let quota_c = quota.clone();
                    tokio::spawn(async move {
                        handle_client(stream, cfg_c, db_c, media_c, quota_c).await;
                    });
                }
            }
        }
    });

    Ok(WebAppHandle {
        shutdown_tx: Some(tx),
        running_port: port,
    })
}

async fn handle_client(
    mut stream: tokio::net::TcpStream,
    cfg: WebAppConfig,
    db: Arc<Database>,
    media: Arc<MediaEngine>,
    quota: Arc<CloudQuotaEngine>,
) {
    let mut buf = vec![0u8; 32768];
    let Ok(n) = stream.read(&mut buf).await else { return; };
    if n == 0 {
        return;
    }

    let raw = String::from_utf8_lossy(&buf[..n]).to_string();
    let mut parts = raw.splitn(2, "\r\n\r\n");
    let header_block = parts.next().unwrap_or("");
    let mut body = parts.next().unwrap_or("").to_string();

    let mut lines = header_block.lines();
    let req_line = lines.next().unwrap_or("");
    let mut req_parts = req_line.split_whitespace();
    let method = req_parts.next().unwrap_or("GET");
    let full_target = req_parts.next().unwrap_or("/");

    let mut headers: HashMap<String, String> = HashMap::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_lowercase(), v.trim().to_string());
        }
    }

    // Read remaining body if Content-Length exceeds first chunk
    if let Some(cl) = headers
        .get("content-length")
        .and_then(|s| s.parse::<usize>().ok())
    {
        while body.len() < cl && body.len() < 128 * 1024 {
            let mut extra = vec![0u8; 8192];
            match tokio::time::timeout(
                std::time::Duration::from_millis(800),
                stream.read(&mut extra),
            )
            .await
            {
                Ok(Ok(m)) if m > 0 => body.push_str(&String::from_utf8_lossy(&extra[..m])),
                _ => break,
            }
        }
    }

    if method == "OPTIONS" {
        let resp = "HTTP/1.1 204 No Content\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Headers: Content-Type, Authorization, X-Session-Token, X-Access-Pin\r\nAccess-Control-Allow-Methods: GET, POST, OPTIONS\r\nAccess-Control-Allow-Private-Network: true\r\n\r\n";
        let _ = stream.write_all(resp.as_bytes()).await;
        return;
    }

    let (path, query_str) = full_target.split_once('?').unwrap_or((full_target, ""));
    let query = parse_query(query_str);

    // Public routes: HTML shell, shared JS adapter & PWA manifest
    if path == "/" || path == "/index.html" {
        send_bytes(&mut stream, "200 OK", "text/html; charset=utf-8", WEB_APP_HTML.as_bytes()).await;
        return;
    }
    if path == "/cctv-shared.js" {
        const SHARED_JS: &str = include_str!("../../pwa/cctv-shared.js");
        send_bytes(&mut stream, "200 OK", "application/javascript; charset=utf-8", SHARED_JS.as_bytes()).await;
        return;
    }
    if path == "/icon.png" || path == "/apple-touch-icon.png" || path == "/icon-dark.png" || path == "/icon.svg" {
        const ICON_DARK: &[u8] = include_bytes!("../icons/128x128@2x.png");
        send_bytes(&mut stream, "200 OK", "image/png", ICON_DARK).await;
        return;
    }
    if path == "/icon-light.png" {
        const ICON_LIGHT: &[u8] = include_bytes!("../icons/icon-light-256.png");
        send_bytes(&mut stream, "200 OK", "image/png", ICON_LIGHT).await;
        return;
    }
    if path == "/sw.js" {
        let sw = r##"self.addEventListener('install', e => { self.skipWaiting(); });
self.addEventListener('activate', e => { e.waitUntil(self.clients.claim()); });
self.addEventListener('fetch', e => {
  if (e.request.method !== 'GET' || e.request.url.includes('/api/')) return;
  e.respondWith(fetch(e.request).catch(() => caches.match(e.request)));
});"##;
        send_bytes(&mut stream, "200 OK", "application/javascript; charset=utf-8", sw.as_bytes()).await;
        return;
    }
    if path == "/manifest.json" {
        let manifest = json!({
            "name": "CCTV Manager · Mobile PWA & KTV",
            "short_name": "CCTV Manager",
            "start_url": "/",
            "display": "standalone",
            "background_color": "#080d18",
            "theme_color": "#2563eb",
            "icons": [
                { "src": "/icon.png", "sizes": "256x256", "type": "image/png", "purpose": "any maskable" }
            ]
        })
        .to_string();
        send_bytes(&mut stream, "200 OK", "application/manifest+json", manifest.as_bytes()).await;
        return;
    }

    // Cloud Event Webhook Receiver (IMOU / EZVIZ / HikCentral) — responds < 5ms, uses dedicated Webhook Secret
    if method == "POST" && path.starts_with("/api/webhooks/") {
        let provider = path.trim_start_matches("/api/webhooks/").trim_matches('/');
        let secret = headers
            .get("x-webhook-secret")
            .or_else(|| headers.get("x-imou-secret"))
            .map(|s| s.as_str())
            .or_else(|| query.get("secret").map(|s| s.as_str()));
        let (code, resp_json) = quota.ingest_webhook(provider, secret, &body);
        let status_txt = match code {
            200 => "200 OK",
            401 => "401 Unauthorized",
            503 => "503 Service Unavailable",
            _ => "400 Bad Request",
        };
        send_bytes(&mut stream, status_txt, "application/json", resp_json.as_bytes()).await;
        return;
    }

    let admin_pin = cfg.pin.trim();
    let viewer_pin = cfg.viewer_pin.trim();
    let auth_required = !admin_pin.is_empty() || !viewer_pin.is_empty();
    let peer_ip = stream.peer_addr().map(|a| a.ip().to_string()).unwrap_or_default();

    // Auth Login/Logout endpoints (no ?pin= query leakage)
    if method == "POST" && path == "/api/auth/login" {
        if is_pin_rate_limited(&peer_ip) {
            let err = json!({ "ok": false, "error": "RATE_LIMITED", "message": "Nhập sai PIN quá nhiều lần. Vui lòng thử lại sau 60 giây." }).to_string();
            send_bytes(&mut stream, "429 Too Many Requests", "application/json; charset=utf-8", err.as_bytes()).await;
            return;
        }
        let v = serde_json::from_str::<Value>(&body).unwrap_or_default();
        let pin = v["pin"].as_str().unwrap_or("").trim();
        let role_opt = if !auth_required {
            Some("admin")
        } else if !admin_pin.is_empty() && pin == admin_pin {
            Some("admin")
        } else if !viewer_pin.is_empty() && pin == viewer_pin {
            Some("viewer")
        } else {
            None
        };
        match role_opt {
            Some(role) => {
                clear_pin_failure(&peer_ip);
                let token = create_session(role);
                record_audit(&db, "auth_login", &peer_ip, true, role);
                let out = json!({
                    "ok": true,
                    "role": role,
                    "token": token,
                    "expires_in": 86400
                })
                .to_string();
                let cookie = format!("cctv_session={token}; Path=/; HttpOnly; SameSite=Lax; Max-Age=86400");
                send_bytes_with_cookie(&mut stream, "200 OK", "application/json; charset=utf-8", out.as_bytes(), Some(&cookie)).await;
            }
            None => {
                record_pin_failure(&peer_ip);
                record_audit(&db, "auth_login", &peer_ip, false, "invalid_pin");
                let err = json!({ "ok": false, "error": "PIN_INVALID", "message": "Mã PIN không đúng." }).to_string();
                send_bytes(&mut stream, "401 Unauthorized", "application/json; charset=utf-8", err.as_bytes()).await;
            }
        }
        return;
    }

    if method == "POST" && path == "/api/auth/logout" {
        if let Some(tok) = extract_session_token(&headers) {
            revoke_session(&tok);
        }
        let out = json!({"ok": true}).to_string();
        send_bytes_with_cookie(
            &mut stream,
            "200 OK",
            "application/json; charset=utf-8",
            out.as_bytes(),
            Some("cctv_session=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0"),
        )
        .await;
        return;
    }

    // Resolve session role for /api/* (NO ?pin= query param allowed)
    let mut session_role = "admin".to_string();
    if path.starts_with("/api/") && auth_required {
        if let Some(tok) = extract_session_token(&headers) {
            if let Some(r) = lookup_session_role(&tok) {
                session_role = r;
            } else {
                let err = json!({ "error": "SESSION_EXPIRED", "message": "Phiên đăng nhập hết hạn. Vui lòng nhập lại mã PIN." }).to_string();
                send_bytes(&mut stream, "401 Unauthorized", "application/json; charset=utf-8", err.as_bytes()).await;
                return;
            }
        } else if let Some(legacy_pin) = headers.get("x-access-pin").map(|s| s.trim()) {
            if is_pin_rate_limited(&peer_ip) {
                let err = json!({ "error": "RATE_LIMITED", "message": "Nhập sai PIN quá nhiều lần. Vui lòng thử lại sau 60 giây." }).to_string();
                send_bytes(&mut stream, "429 Too Many Requests", "application/json; charset=utf-8", err.as_bytes()).await;
                return;
            }
            if !admin_pin.is_empty() && legacy_pin == admin_pin {
                clear_pin_failure(&peer_ip);
                session_role = "admin".to_string();
            } else if !viewer_pin.is_empty() && legacy_pin == viewer_pin {
                clear_pin_failure(&peer_ip);
                session_role = "viewer".to_string();
            } else {
                record_pin_failure(&peer_ip);
                let err = json!({ "error": "PIN_REQUIRED", "message": "Vui lòng nhập mã PIN truy cập Web App" }).to_string();
                send_bytes(&mut stream, "401 Unauthorized", "application/json; charset=utf-8", err.as_bytes()).await;
                return;
            }
        } else {
            let err = json!({ "error": "PIN_REQUIRED", "message": "Vui lòng đăng nhập bằng mã PIN (POST /api/auth/login)." }).to_string();
            send_bytes(&mut stream, "401 Unauthorized", "application/json; charset=utf-8", err.as_bytes()).await;
            return;
        }
    }

    if method == "GET" && path == "/api/auth/me" {
        let out = json!({
            "ok": true,
            "role": session_role,
            "auth_required": auth_required,
            "has_viewer_pin": !viewer_pin.is_empty()
        })
        .to_string();
        send_bytes(&mut stream, "200 OK", "application/json; charset=utf-8", out.as_bytes()).await;
        return;
    }

    // Enforce Admin-only role on write/destructive endpoints
    let is_admin = session_role == "admin";
    let admin_only = matches!(
        (method, path),
        ("POST", "/api/cameras/save")
            | ("POST", "/api/cameras/delete")
            | ("POST", "/api/field/sadp-modify")
            | ("POST", "/api/field/sadp-batch")
            | ("POST", "/api/field/sadp-activate")
            | ("POST", "/api/field/sadp-add-camera")
            | ("POST", "/api/field/poe-reboot")
            | ("POST", "/api/field/poe-watchdog")
            | ("POST", "/api/field/nvr-action")
            | ("POST", "/api/field/nvr-ntp")
            | ("POST", "/api/field/nvr-osd")
            | ("POST", "/api/field/nvr-buzzer")
            | ("POST", "/api/field/nvr-backup")
            | ("POST", "/api/field/nvr-cmos-check")
            | ("POST", "/api/field/topology")
            | ("POST", "/api/field/rollback")
    );
    if admin_only && !is_admin {
        let err = json!({ "ok": false, "error": "ADMIN_REQUIRED", "message": "Tài khoản Viewer chỉ có quyền xem — cần đăng nhập PIN Admin để thao tác ghi/reset." }).to_string();
        send_bytes(&mut stream, "403 Forbidden", "application/json; charset=utf-8", err.as_bytes()).await;
        return;
    }

    match (method, path) {
        ("GET", "/api/info") => {
            let cams = db.list_cameras().unwrap_or_default();
            let safe_cams: Vec<Value> = cams
                .iter()
                .map(|c| {
                    json!({
                        "id": c.id,
                        "name": c.name,
                        "brand": c.brand,
                        "model": c.model,
                        "ip": c.ip,
                        "status": c.status,
                        "stream_profile": c.stream_profile,
                        "recording_mode": c.recording_mode,
                        "group_name": c.group_name
                    })
                })
                .collect();
            let evs = db.list_events(None, None, None, None).unwrap_or_default();
            let recent_evs: Vec<Value> = evs
                .into_iter()
                .take(20)
                .map(|e| {
                    json!({
                        "id": e.id,
                        "camera_name": e.camera_name,
                        "event_type": e.event_type,
                        "summary": e.summary,
                        "gemini_analysis": e.gemini_analysis,
                        "created_at": e.created_at
                    })
                })
                .collect();
            let payload = json!({
                "app": "CCTV Manager · Tauri v2 Web App",
                "pin_protected": !cfg.pin.trim().is_empty(),
                "allow_ptz": cfg.allow_ptz,
                "go2rtc_running": media.is_go2rtc_running(),
                "cameras": safe_cams,
                "events": recent_evs
            })
            .to_string();
            send_bytes(&mut stream, "200 OK", "application/json; charset=utf-8", payload.as_bytes()).await;
        }

        ("GET", "/api/frame.jpeg") => {
            let cam_id = query.get("id").cloned().unwrap_or_default();
            let q = query.get("q").map(|s| s.as_str()).unwrap_or("sub");
            let stream_name = format!("{cam_id}_{}", if q == "hd" || q == "main" { "main" } else { "sub" });
            let go2rtc_url = format!(
                "http://127.0.0.1:{}/api/frame.jpeg?src={}",
                media.go2rtc_port, stream_name
            );
            let client = reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(6))
                .build();
            if let Ok(c) = client {
                if let Ok(resp) = c.get(&go2rtc_url).send().await {
                    if resp.status().is_success() {
                        if let Ok(bytes) = resp.bytes().await {
                            send_bytes(&mut stream, "200 OK", "image/jpeg", &bytes).await;
                            return;
                        }
                    }
                }
            }
            send_bytes(&mut stream, "502 Bad Gateway", "text/plain", b"Frame unavailable").await;
        }

        ("POST", "/api/webrtc") => {
            let cam_id = query.get("id").cloned().unwrap_or_default();
            let q = query.get("q").map(|s| s.as_str()).unwrap_or("sub");
            let stream_name = format!("{cam_id}_{}", if q == "hd" || q == "main" { "main" } else { "sub" });
            let go2rtc_url = format!(
                "http://127.0.0.1:{}/api/webrtc?src={}",
                media.go2rtc_port, stream_name
            );
            let client = reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(12))
                .build();
            if let Ok(c) = client {
                if let Ok(resp) = c
                    .post(&go2rtc_url)
                    .header("Content-Type", "application/sdp")
                    .body(body)
                    .send()
                    .await
                {
                    let ok = resp.status().is_success();
                    let answer = resp.text().await.unwrap_or_default();
                    if ok {
                        send_bytes(&mut stream, "201 Created", "application/sdp", answer.as_bytes()).await;
                        return;
                    }
                    send_bytes(&mut stream, "502 Bad Gateway", "text/plain", answer.as_bytes()).await;
                    return;
                }
            }
            send_bytes(&mut stream, "502 Bad Gateway", "text/plain", b"WebRTC unavailable").await;
        }

        ("GET", "/api/stream.mp4") => {
            let cam_id = query.get("id").cloned().unwrap_or_default();
            let q = query.get("q").map(|s| s.as_str()).unwrap_or("sub");
            let stream_name = format!("{cam_id}_{}", if q == "hd" || q == "main" { "main" } else { "sub" });
            let go2rtc_url = format!(
                "http://127.0.0.1:{}/api/stream.mp4?src={}",
                media.go2rtc_port, stream_name
            );
            let client = reqwest::Client::new();
            if let Ok(mut resp) = client.get(&go2rtc_url).send().await {
                if resp.status().is_success() {
                    let ct = resp
                        .headers()
                        .get("content-type")
                        .and_then(|v| v.to_str().ok())
                        .unwrap_or("video/mp4")
                        .to_string();
                    let hdr = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: {ct}\r\nCache-Control: no-store\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n"
                    );
                    if stream.write_all(hdr.as_bytes()).await.is_err() {
                        return;
                    }
                    while let Ok(Some(chunk)) = resp.chunk().await {
                        if stream.write_all(&chunk).await.is_err() {
                            break;
                        }
                    }
                    return;
                }
            }
            send_bytes(&mut stream, "502 Bad Gateway", "text/plain", b"Stream unavailable").await;
        }

        ("POST", "/api/ptz") => {
            if !cfg.allow_ptz {
                let err = json!({"error": "PTZ từ Web App đang bị tắt"}).to_string();
                send_bytes(&mut stream, "403 Forbidden", "application/json", err.as_bytes()).await;
                return;
            }
            if let Ok(cmd) = serde_json::from_str::<PtzCommand>(&body) {
                let cams = db.list_cameras().unwrap_or_default();
                if let Some(cam) = cams.iter().find(|c| c.id == cmd.camera_id) {
                    match dispatch_ptz(cam, &cmd, &media.app_data_dir).await {
                        Ok(msg) => {
                            let ok = json!({"ok": true, "message": msg}).to_string();
                            send_bytes(&mut stream, "200 OK", "application/json", ok.as_bytes()).await;
                        }
                        Err(e) => {
                            let err = json!({"ok": false, "error": e}).to_string();
                            send_bytes(&mut stream, "500 Internal Server Error", "application/json", err.as_bytes()).await;
                        }
                    }
                    return;
                }
            }
            let err = json!({"ok": false, "error": "Invalid PTZ request"}).to_string();
            send_bytes(&mut stream, "400 Bad Request", "application/json", err.as_bytes()).await;
        }

        ("GET", "/api/field/infra") => {
            let nvrs = db.list_nvrs().unwrap_or_default();
            let safe_nvrs: Vec<Value> = nvrs
                .iter()
                .map(|n| {
                    json!({
                        "id": n.id,
                        "name": n.name,
                        "brand": n.brand,
                        "host": n.host,
                        "http_port": n.http_port,
                        "rtsp_port": n.rtsp_port,
                        "channel_count": n.channel_count,
                        "status": n.status
                    })
                })
                .collect();
            let switches: Vec<PoeSwitchDevice> = db.get_kv("poe_switches");
            let safe_sws: Vec<Value> = switches
                .iter()
                .map(|s| {
                    json!({
                        "id": s.id,
                        "name": s.name,
                        "brand": s.brand,
                        "model": s.model,
                        "ip": s.ip,
                        "http_port": s.http_port,
                        "total_ports": s.total_ports,
                        "poe_budget_w": s.poe_budget_w,
                        "location": s.location,
                        "status": s.status,
                        "port_notes": s.port_notes
                    })
                })
                .collect();
            let payload = json!({
                "ok": true,
                "nvrs": safe_nvrs,
                "switches": safe_sws
            })
            .to_string();
            send_bytes(&mut stream, "200 OK", "application/json; charset=utf-8", payload.as_bytes()).await;
        }

        ("POST", "/api/field/port-scan") => {
            let host = serde_json::from_str::<Value>(&body)
                .ok()
                .and_then(|v| v["host"].as_str().map(|s| s.to_string()))
                .unwrap_or_default();
            match field_tools::scan_cctv_ports(host).await {
                Ok(rep) => {
                    let out = json!({"ok": true, "report": rep}).to_string();
                    send_bytes(&mut stream, "200 OK", "application/json; charset=utf-8", out.as_bytes()).await;
                }
                Err(e) => {
                    let out = json!({"ok": false, "error": e}).to_string();
                    send_bytes(&mut stream, "400 Bad Request", "application/json; charset=utf-8", out.as_bytes()).await;
                }
            }
        }

        ("POST", "/api/field/ping") => {
            let v = serde_json::from_str::<Value>(&body).unwrap_or_default();
            let host = v["host"].as_str().unwrap_or("").to_string();
            let count = v["count"].as_u64().unwrap_or(4).clamp(1, 10) as u8;
            match field_tools::ping_host_stats(host, count).await {
                Ok(rep) => {
                    let out = json!({"ok": true, "report": rep}).to_string();
                    send_bytes(&mut stream, "200 OK", "application/json; charset=utf-8", out.as_bytes()).await;
                }
                Err(e) => {
                    let out = json!({"ok": false, "error": e}).to_string();
                    send_bytes(&mut stream, "400 Bad Request", "application/json; charset=utf-8", out.as_bytes()).await;
                }
            }
        }

        ("POST", "/api/field/nvr-action") => {
            let v = serde_json::from_str::<Value>(&body).unwrap_or_default();
            let nvr_id = v["nvr_id"].as_str().unwrap_or("");
            let action = v["action"].as_str().unwrap_or("check");
            match field_tools::nvr_quick_action_shared(&db, nvr_id, action).await {
                Ok(msg) => {
                    let out = json!({"ok": true, "message": msg}).to_string();
                    send_bytes(&mut stream, "200 OK", "application/json; charset=utf-8", out.as_bytes()).await;
                }
                Err(e) => {
                    let out = json!({"ok": false, "error": e}).to_string();
                    send_bytes(&mut stream, "400 Bad Request", "application/json; charset=utf-8", out.as_bytes()).await;
                }
            }
        }

        ("POST", "/api/field/poe-reboot") => {
            let v = serde_json::from_str::<Value>(&body).unwrap_or_default();
            let switch_id = v["switch_id"].as_str().unwrap_or("");
            let port_no = v["port_no"].as_u64().unwrap_or(1) as u16;
            let res = field_tools::reboot_poe_port_shared(&db, switch_id, port_no).await;
            record_audit(&db, "poe_reboot", &format!("{switch_id}:P{port_no}"), res.is_ok(), "");
            match res {
                Ok(msg) => {
                    let out = json!({"ok": true, "message": msg}).to_string();
                    send_bytes(&mut stream, "200 OK", "application/json; charset=utf-8", out.as_bytes()).await;
                }
                Err(e) => {
                    let out = json!({"ok": false, "error": e}).to_string();
                    send_bytes(&mut stream, "400 Bad Request", "application/json; charset=utf-8", out.as_bytes()).await;
                }
            }
        }

        ("GET", "/api/field/sadp-scan") => {
            let existing: Vec<String> = db
                .list_cameras()
                .unwrap_or_default()
                .into_iter()
                .map(|c| c.ip)
                .collect();
            let res = tokio::task::spawn_blocking(move || sadp::sadp_discover_devices(&existing, None))
                .await
                .unwrap_or_else(|e| Err(e.to_string()));
            match res {
                Ok(list) => {
                    let out = json!({"ok": true, "devices": list}).to_string();
                    send_bytes(&mut stream, "200 OK", "application/json; charset=utf-8", out.as_bytes()).await;
                }
                Err(e) => {
                    let out = json!({"ok": false, "error": e}).to_string();
                    send_bytes(&mut stream, "500 Internal Server Error", "application/json; charset=utf-8", out.as_bytes()).await;
                }
            }
        }

        ("POST", "/api/field/sadp-modify") => {
            match serde_json::from_str::<sadp::SadpModifyNetworkRequest>(&body) {
                Ok(req) => match sadp::sadp_modify_network(req).await {
                    Ok(msg) => {
                        let out = json!({"ok": true, "message": msg}).to_string();
                        send_bytes(&mut stream, "200 OK", "application/json; charset=utf-8", out.as_bytes()).await;
                    }
                    Err(e) => {
                        let out = json!({"ok": false, "error": e}).to_string();
                        send_bytes(&mut stream, "400 Bad Request", "application/json; charset=utf-8", out.as_bytes()).await;
                    }
                },
                Err(e) => {
                    let out = json!({"ok": false, "error": format!("Dữ liệu không hợp lệ: {e}")}).to_string();
                    send_bytes(&mut stream, "400 Bad Request", "application/json; charset=utf-8", out.as_bytes()).await;
                }
            }
        }

        ("POST", "/api/field/sadp-batch") => {
            match serde_json::from_str::<sadp::SadpBatchIpRequest>(&body) {
                Ok(req) => match sadp::sadp_batch_modify_ip(req).await {
                    Ok(outcomes) => {
                        let out = json!({"ok": true, "outcomes": outcomes}).to_string();
                        send_bytes(&mut stream, "200 OK", "application/json; charset=utf-8", out.as_bytes()).await;
                    }
                    Err(e) => {
                        let out = json!({"ok": false, "error": e}).to_string();
                        send_bytes(&mut stream, "400 Bad Request", "application/json; charset=utf-8", out.as_bytes()).await;
                    }
                },
                Err(e) => {
                    let out = json!({"ok": false, "error": format!("Dữ liệu không hợp lệ: {e}")}).to_string();
                    send_bytes(&mut stream, "400 Bad Request", "application/json; charset=utf-8", out.as_bytes()).await;
                }
            }
        }

        ("POST", "/api/field/sadp-activate") => {
            match serde_json::from_str::<sadp::SadpActivateRequest>(&body) {
                Ok(req) => match sadp::sadp_activate_device(req).await {
                    Ok(msg) => {
                        let out = json!({"ok": true, "message": msg}).to_string();
                        send_bytes(&mut stream, "200 OK", "application/json; charset=utf-8", out.as_bytes()).await;
                    }
                    Err(e) => {
                        let out = json!({"ok": false, "error": e}).to_string();
                        send_bytes(&mut stream, "400 Bad Request", "application/json; charset=utf-8", out.as_bytes()).await;
                    }
                },
                Err(e) => {
                    let out = json!({"ok": false, "error": format!("Dữ liệu không hợp lệ: {e}")}).to_string();
                    send_bytes(&mut stream, "400 Bad Request", "application/json; charset=utf-8", out.as_bytes()).await;
                }
            }
        }

        ("POST", "/api/field/sadp-reset-xml") => {
            let v = serde_json::from_str::<Value>(&body).unwrap_or_default();
            let mac = v["mac"].as_str().unwrap_or("").to_string();
            let ip = v["ip"].as_str().unwrap_or("").to_string();
            let serial = v["serial"].as_str().unwrap_or("").to_string();
            match sadp::sadp_export_reset_xml(&media.app_data_dir, mac, ip, serial.clone(), None).await {
                Ok(path) => {
                    let xml_content = std::fs::read_to_string(&path).unwrap_or_default();
                    let fname = std::path::Path::new(&path)
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("ResetPassword.xml")
                        .to_string();
                    let out = json!({
                        "ok": true,
                        "filename": fname,
                        "xml": xml_content
                    })
                    .to_string();
                    send_bytes(&mut stream, "200 OK", "application/json; charset=utf-8", out.as_bytes()).await;
                }
                Err(e) => {
                    let out = json!({"ok": false, "error": e}).to_string();
                    send_bytes(&mut stream, "400 Bad Request", "application/json; charset=utf-8", out.as_bytes()).await;
                }
            }
        }

        ("POST", "/api/field/sadp-add-camera") => {
            let v = serde_json::from_str::<Value>(&body).unwrap_or_default();
            let ip = v["ip"].as_str().unwrap_or("").trim().to_string();
            if ip.is_empty() {
                let out = json!({"ok": false, "error": "Thiếu IP camera"}).to_string();
                send_bytes(&mut stream, "400 Bad Request", "application/json", out.as_bytes()).await;
                return;
            }
            let brand = v["brand"].as_str().unwrap_or("ONVIF").to_string();
            let model = v["model"].as_str().unwrap_or("").to_string();
            let mac = v["mac"].as_str().unwrap_or("").to_string();
            let serial = v["serial"].as_str().unwrap_or("").to_string();
            let user = v["username"].as_str().unwrap_or("admin").to_string();
            let pass = v["password"].as_str().unwrap_or("").to_string();
            let http_port = v["http_port"].as_u64().unwrap_or(80) as u16;
            let rtsp_port = v["rtsp_port"].as_u64().unwrap_or(554) as u16;
            let b_low = brand.to_lowercase();
            let auth = if pass.is_empty() {
                String::new()
            } else {
                format!("{user}:{pass}@")
            };
            let (main_rtsp, sub_rtsp, proto) = if b_low.contains("hik") || b_low.contains("hilook") {
                (
                    format!("rtsp://{auth}{ip}:{rtsp_port}/Streaming/Channels/101"),
                    format!("rtsp://{auth}{ip}:{rtsp_port}/Streaming/Channels/102"),
                    "isapi",
                )
            } else if b_low.contains("ezviz") {
                (
                    format!("rtsp://{auth}{ip}:{rtsp_port}/h264/ch1/main/av_stream"),
                    format!("rtsp://{auth}{ip}:{rtsp_port}/h264/ch1/sub/av_stream"),
                    "isapi",
                )
            } else if b_low.contains("xmeye") || b_low.contains("icsee") || b_low.contains("dvrip") {
                let dp = if rtsp_port == 554 { 34567 } else { rtsp_port };
                (
                    format!("dvrip://{auth}{ip}:{dp}?channel=0&subtype=0"),
                    format!("dvrip://{auth}{ip}:{dp}?channel=0&subtype=1"),
                    "dvrip",
                )
            } else if b_low.contains("tapo") {
                (
                    format!("rtsp://{auth}{ip}:{rtsp_port}/stream1"),
                    format!("rtsp://{auth}{ip}:{rtsp_port}/stream2"),
                    "onvif",
                )
            } else if b_low.contains("unv") || b_low.contains("uniview") {
                (
                    format!("rtsp://{auth}{ip}:{rtsp_port}/unicast/c1/s0/live"),
                    format!("rtsp://{auth}{ip}:{rtsp_port}/unicast/c1/s1/live"),
                    "onvif",
                )
            } else if b_low.contains("hi3510") || b_low.contains("danale") || b_low.contains("zesic") || b_low.contains("j-tech") || b_low.contains("zosi") {
                (
                    format!("rtsp://{auth}{ip}:{rtsp_port}/11"),
                    format!("rtsp://{auth}{ip}:{rtsp_port}/12"),
                    "hi3510",
                )
            } else {
                (
                    format!("rtsp://{auth}{ip}:{rtsp_port}/cam/realmonitor?channel=1&subtype=0"),
                    format!("rtsp://{auth}{ip}:{rtsp_port}/cam/realmonitor?channel=1&subtype=1"),
                    "dhip",
                )
            };
            let cam = Camera {
                id: format!("cam_{}", &uuid::Uuid::new_v4().to_string()[..8]),
                name: format!("{brand} {ip}"),
                brand,
                model,
                ip: ip.clone(),
                port: rtsp_port,
                onvif_port: http_port,
                username: user,
                password: pass,
                main_rtsp,
                sub_rtsp,
                use_tcp: true,
                stream_profile: "sub".to_string(),
                group_name: "SADP Mobile".to_string(),
                nvr_id: None,
                channel: 1,
                recording_mode: "off".to_string(),
                ai_enabled: false,
                status: "online".to_string(),
                serial,
                mac,
                role: "normal".to_string(),
                ptz_supported: true,
                onvif_pullpoint: false,
                control_protocol: proto.to_string(),
                created_at: chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
            };
            match db.upsert_camera(&cam) {
                Ok(_) => {
                    let _ = media.sync_camera_to_go2rtc(&cam).await;
                    let out = json!({"ok": true, "message": format!("Đã thêm camera {} vào CCTV Manager!", cam.name)}).to_string();
                    send_bytes(&mut stream, "200 OK", "application/json; charset=utf-8", out.as_bytes()).await;
                }
                Err(e) => {
                    let out = json!({"ok": false, "error": e}).to_string();
                    send_bytes(&mut stream, "500 Internal Server Error", "application/json", out.as_bytes()).await;
                }
            }
        }

        ("POST", "/api/cameras/save") => {
            let v = serde_json::from_str::<Value>(&body).unwrap_or_default();
            let ip = v["ip"].as_str().unwrap_or("").trim().to_string();
            let mut main_rtsp = v["main_rtsp"].as_str().unwrap_or("").trim().to_string();
            let mut sub_rtsp = v["sub_rtsp"].as_str().unwrap_or("").trim().to_string();
            if ip.is_empty() && main_rtsp.is_empty() {
                let out = json!({"ok": false, "error": "Cần nhập IP hoặc URL RTSP"}).to_string();
                send_bytes(&mut stream, "400 Bad Request", "application/json; charset=utf-8", out.as_bytes()).await;
                return;
            }
            let brand = v["brand"].as_str().unwrap_or("ONVIF").to_string();
            let user = v["username"].as_str().unwrap_or("admin").to_string();
            let pass = v["password"].as_str().unwrap_or("").to_string();
            let port = v["port"].as_u64().unwrap_or(554) as u16;
            let http_port = v["onvif_port"].as_u64().unwrap_or(80) as u16;
            let ch = v["channel"].as_u64().unwrap_or(1).max(1) as u16;
            if main_rtsp.is_empty() {
                let auth = if pass.is_empty() { String::new() } else { format!("{user}:{pass}@") };
                let bl = brand.to_lowercase();
                let (m, s) = if bl.contains("hik") || bl.contains("hilook") {
                    (format!("rtsp://{auth}{ip}:{port}/Streaming/Channels/{ch}01"), format!("rtsp://{auth}{ip}:{port}/Streaming/Channels/{ch}02"))
                } else if bl.contains("ezviz") {
                    (format!("rtsp://{auth}{ip}:{port}/h264/ch{ch}/main/av_stream"), format!("rtsp://{auth}{ip}:{port}/h264/ch{ch}/sub/av_stream"))
                } else if bl.contains("xmeye") || bl.contains("icsee") || bl.contains("dvrip") {
                    let dp = if port == 554 { 34567 } else { port };
                    let c0 = ch.saturating_sub(1);
                    (format!("dvrip://{auth}{ip}:{dp}?channel={c0}&subtype=0"), format!("dvrip://{auth}{ip}:{dp}?channel={c0}&subtype=1"))
                } else if bl.contains("tapo") {
                    (format!("rtsp://{auth}{ip}:{port}/stream1"), format!("rtsp://{auth}{ip}:{port}/stream2"))
                } else if bl.contains("unv") || bl.contains("uniview") {
                    (format!("rtsp://{auth}{ip}:{port}/unicast/c{ch}/s0/live"), format!("rtsp://{auth}{ip}:{port}/unicast/c{ch}/s1/live"))
                } else if bl.contains("hi3510") || bl.contains("danale") || bl.contains("zesic") || bl.contains("j-tech") || bl.contains("zosi") {
                    (format!("rtsp://{auth}{ip}:{port}/11"), format!("rtsp://{auth}{ip}:{port}/12"))
                } else {
                    (format!("rtsp://{auth}{ip}:{port}/cam/realmonitor?channel={ch}&subtype=0"), format!("rtsp://{auth}{ip}:{port}/cam/realmonitor?channel={ch}&subtype=1"))
                };
                main_rtsp = m;
                if sub_rtsp.is_empty() { sub_rtsp = s; }
            }
            let id = v["id"].as_str().filter(|s| !s.trim().is_empty()).map(|s| s.to_string())
                .unwrap_or_else(|| format!("cam_{}", &uuid::Uuid::new_v4().to_string()[..8]));
            let cam = Camera {
                id,
                name: v["name"].as_str().filter(|s| !s.trim().is_empty()).map(|s| s.to_string()).unwrap_or_else(|| format!("{brand} {ip}")),
                brand,
                model: v["model"].as_str().unwrap_or("").to_string(),
                ip,
                port,
                onvif_port: http_port,
                username: user,
                password: pass,
                main_rtsp,
                sub_rtsp,
                use_tcp: v["use_tcp"].as_bool().unwrap_or(true),
                stream_profile: v["stream_profile"].as_str().unwrap_or("sub").to_string(),
                group_name: v["group_name"].as_str().unwrap_or("Mobile").to_string(),
                nvr_id: v["nvr_id"].as_str().filter(|s| !s.is_empty()).map(|s| s.to_string()),
                channel: ch,
                recording_mode: v["recording_mode"].as_str().unwrap_or("off").to_string(),
                ai_enabled: v["ai_enabled"].as_bool().unwrap_or(false),
                status: "online".to_string(),
                serial: v["serial"].as_str().unwrap_or("").to_string(),
                mac: v["mac"].as_str().unwrap_or("").to_string(),
                role: v["role"].as_str().unwrap_or("normal").to_string(),
                ptz_supported: v["ptz_supported"].as_bool().unwrap_or(true),
                onvif_pullpoint: v["onvif_pullpoint"].as_bool().unwrap_or(false),
                control_protocol: v["control_protocol"].as_str().unwrap_or("auto").to_string(),
                created_at: chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
            };
            match db.upsert_camera(&cam) {
                Ok(_) => {
                    record_audit(&db, "camera_save", &cam.ip, true, &cam.name);
                    let _ = media.sync_camera_to_go2rtc(&cam).await;
                    let out = json!({"ok": true, "camera": cam.id, "message": format!("Đã lưu camera {}", cam.name)}).to_string();
                    send_bytes(&mut stream, "200 OK", "application/json; charset=utf-8", out.as_bytes()).await;
                }
                Err(e) => {
                    record_audit(&db, "camera_save", &cam.ip, false, &e);
                    let out = json!({"ok": false, "error": e}).to_string();
                    send_bytes(&mut stream, "500 Internal Server Error", "application/json; charset=utf-8", out.as_bytes()).await;
                }
            }
        }

        ("POST", "/api/cameras/delete") => {
            let v = serde_json::from_str::<Value>(&body).unwrap_or_default();
            let id = v["id"].as_str().unwrap_or("").trim();
            if id.is_empty() {
                let out = json!({"ok": false, "error": "Thiếu ID camera"}).to_string();
                send_bytes(&mut stream, "400 Bad Request", "application/json; charset=utf-8", out.as_bytes()).await;
                return;
            }
            media.stop_recording(id);
            let res = db.delete_camera(id);
            record_audit(&db, "camera_delete", id, res.is_ok(), "");
            match res {
                Ok(_) => {
                    let out = json!({"ok": true, "message": "Đã xóa camera"}).to_string();
                    send_bytes(&mut stream, "200 OK", "application/json; charset=utf-8", out.as_bytes()).await;
                }
                Err(e) => {
                    let out = json!({"ok": false, "error": e}).to_string();
                    send_bytes(&mut stream, "500 Internal Server Error", "application/json; charset=utf-8", out.as_bytes()).await;
                }
            }
        }

        ("POST", "/api/field/nvr-ntp") => {
            let v = serde_json::from_str::<Value>(&body).unwrap_or_default();
            let nvr_id = v["nvr_id"].as_str().unwrap_or("");
            let ntp_host = v["ntp_host"].as_str().unwrap_or("vn.pool.ntp.org");
            let ntp_port = v["ntp_port"].as_u64().unwrap_or(123) as u16;
            let interval = v["interval_min"].as_u64().unwrap_or(60) as u32;
            let tz = v["timezone"].as_str().unwrap_or("CST-7:00:00");
            let Some(nvr) = db.list_nvrs().unwrap_or_default().into_iter().find(|n| n.id == nvr_id) else {
                let out = json!({"ok": false, "error": "Không tìm thấy đầu thu"}).to_string();
                send_bytes(&mut stream, "404 Not Found", "application/json; charset=utf-8", out.as_bytes()).await;
                return;
            };
            let bl = nvr.brand.to_lowercase();
            let res = if bl.contains("hik") || bl.contains("hilook") || bl.contains("ezviz") {
                crate::drivers::hikvision_isapi::set_ntp_config(&nvr.host, nvr.http_port, &nvr.username, &nvr.password, ntp_host, ntp_port, interval, tz).await
            } else if bl.contains("xmeye") || bl.contains("icsee") || bl.contains("dvrip") {
                let h = nvr.host.clone();
                let u = nvr.username.clone();
                let p = nvr.password.clone();
                let s = ntp_host.to_string();
                let port = nvr.server_port;
                tokio::task::spawn_blocking(move || {
                    crate::drivers::dvrip::set_ntp_sync(&h, port, &u, &p, &s, ntp_port, interval, 22)
                }).await.unwrap_or_else(|e| Err(e.to_string()))
            } else if bl.contains("unv") || bl.contains("uniview") {
                crate::drivers::unv_lapi::set_ntp_config(&nvr.host, nvr.http_port, &nvr.username, &nvr.password, ntp_host, ntp_port, interval).await
            } else {
                match crate::drivers::dahua_cgi::set_ntp_config(&nvr.host, nvr.http_port, &nvr.username, &nvr.password, ntp_host, ntp_port, interval).await {
                    Ok(m) => Ok(m),
                    Err(_) => crate::onvif::set_ntp(&nvr.host, nvr.http_port, &nvr.username, &nvr.password, ntp_host, false).await,
                }
            };
            record_audit(&db, "nvr_ntp", &nvr.host, res.is_ok(), ntp_host);
            match res {
                Ok(msg) => {
                    save_config_snapshot(&db, "nvr_ntp", &nvr.id, &nvr.host, 0, json!({"ntp_host": ntp_host, "ntp_port": ntp_port, "interval_min": interval}), &format!("NTP {}:{ntp_port}", ntp_host));
                    let out = json!({"ok": true, "message": msg}).to_string();
                    send_bytes(&mut stream, "200 OK", "application/json; charset=utf-8", out.as_bytes()).await;
                }
                Err(e) => {
                    let out = json!({"ok": false, "error": e}).to_string();
                    send_bytes(&mut stream, "400 Bad Request", "application/json; charset=utf-8", out.as_bytes()).await;
                }
            }
        }

        ("POST", "/api/field/nvr-hdd") => {
            let v = serde_json::from_str::<Value>(&body).unwrap_or_default();
            let nvr_id = v["nvr_id"].as_str().unwrap_or("");
            let action = v["action"].as_str().unwrap_or("status");
            if action == "format" && !is_admin {
                let err = json!({"ok": false, "error": "ADMIN_REQUIRED", "message": "Cần quyền Admin để format ổ cứng!"}).to_string();
                send_bytes(&mut stream, "403 Forbidden", "application/json; charset=utf-8", err.as_bytes()).await;
                return;
            }
            let Some(nvr) = db.list_nvrs().unwrap_or_default().into_iter().find(|n| n.id == nvr_id) else {
                let out = json!({"ok": false, "error": "Không tìm thấy đầu thu"}).to_string();
                send_bytes(&mut stream, "404 Not Found", "application/json; charset=utf-8", out.as_bytes()).await;
                return;
            };
            let bl = nvr.brand.to_lowercase();
            let payload = if action == "format" {
                if !v["confirm"].as_bool().unwrap_or(false) {
                    json!({"ok": false, "error": "Cần confirm=true để format ổ cứng!"})
                } else if bl.contains("hik") || bl.contains("hilook") {
                    let hdd_id = v["hdd_id"].as_str().unwrap_or("1");
                    let res = crate::drivers::hikvision_isapi::format_hdd(&nvr.host, nvr.http_port, &nvr.username, &nvr.password, hdd_id).await;
                    record_audit(&db, "nvr_hdd_format", &format!("{}:HDD{}", nvr.host, hdd_id), res.is_ok(), "");
                    match res {
                        Ok(msg) => json!({"ok": true, "message": msg}),
                        Err(e) => json!({"ok": false, "error": e}),
                    }
                } else {
                    json!({"ok": false, "error": "Format HDD hiện chỉ hỗ trợ Hikvision ISAPI; hãng khác hãy mở Web/IE đầu thu."})
                }
            } else if bl.contains("hik") || bl.contains("hilook") {
                match crate::drivers::hikvision_isapi::get_hdd_status(&nvr.host, nvr.http_port, &nvr.username, &nvr.password).await {
                    Ok(hdds) => json!({"ok": true, "hdds": hdds}),
                    Err(e) => json!({"ok": false, "error": e}),
                }
            } else if bl.contains("xmeye") || bl.contains("dvrip") || bl.contains("icsee") {
                let h = nvr.host.clone();
                let u = nvr.username.clone();
                let p = nvr.password.clone();
                let port = nvr.server_port;
                match tokio::task::spawn_blocking(move || crate::drivers::dvrip::get_config_sync(&h, port, &u, &p, "StorageInfo")).await.unwrap_or_else(|e| Err(e.to_string())) {
                    Ok(data) => json!({"ok": true, "raw": data}),
                    Err(e) => json!({"ok": false, "error": e}),
                }
            } else if bl.contains("unv") || bl.contains("uniview") {
                match crate::drivers::unv_lapi::get_hdd_status(&nvr.host, nvr.http_port, &nvr.username, &nvr.password).await {
                    Ok(data) => json!({"ok": true, "raw": data}),
                    Err(e) => json!({"ok": false, "error": e}),
                }
            } else {
                match crate::drivers::dahua_cgi::get_hdd_status(&nvr.host, nvr.http_port, &nvr.username, &nvr.password).await {
                    Ok(raw) => json!({"ok": true, "raw": raw}),
                    Err(e) => json!({"ok": false, "error": e}),
                }
            };
            let code = if payload["ok"].as_bool().unwrap_or(false) { "200 OK" } else { "400 Bad Request" };
            send_bytes(&mut stream, code, "application/json; charset=utf-8", payload.to_string().as_bytes()).await;
        }

        ("POST", "/api/field/nvr-ddns") => {
            let v = serde_json::from_str::<Value>(&body).unwrap_or_default();
            let nvr_id = v["nvr_id"].as_str().unwrap_or("");
            let action = v["action"].as_str().unwrap_or("get");
            if action == "set" && !is_admin {
                let err = json!({"ok": false, "error": "ADMIN_REQUIRED", "message": "Cần quyền Admin để thay đổi DDNS!"}).to_string();
                send_bytes(&mut stream, "403 Forbidden", "application/json; charset=utf-8", err.as_bytes()).await;
                return;
            }
            let Some(nvr) = db.list_nvrs().unwrap_or_default().into_iter().find(|n| n.id == nvr_id) else {
                let out = json!({"ok": false, "error": "Không tìm thấy đầu thu"}).to_string();
                send_bytes(&mut stream, "404 Not Found", "application/json; charset=utf-8", out.as_bytes()).await;
                return;
            };
            let bl = nvr.brand.to_lowercase();
            let payload = if action == "set" {
                let en = v["enabled"].as_bool().unwrap_or(true);
                let prov = v["provider"].as_str().unwrap_or("NO-IP");
                let host = v["hostname"].as_str().unwrap_or("");
                let u = v["ddns_user"].as_str().unwrap_or("");
                let p = v["ddns_pass"].as_str().unwrap_or("");
                if bl.contains("hik") || bl.contains("hilook") {
                    if let Ok(prev) = crate::drivers::hikvision_isapi::get_ddns(&nvr.host, nvr.http_port, &nvr.username, &nvr.password).await {
                        save_config_snapshot(&db, "nvr_ddns", &nvr.id, &nvr.host, 0, prev, &format!("Trước khi đổi DDNS → {host}"));
                    }
                }
                let res = if bl.contains("hik") || bl.contains("hilook") {
                    crate::drivers::hikvision_isapi::set_ddns(&nvr.host, nvr.http_port, &nvr.username, &nvr.password, en, prov, host, u, p).await
                } else {
                    crate::drivers::dahua_cgi::set_ddns(&nvr.host, nvr.http_port, &nvr.username, &nvr.password, en, prov, host, u, p).await
                };
                record_audit(&db, "nvr_ddns_set", &nvr.host, res.is_ok(), host);
                match res { Ok(m) => json!({"ok": true, "message": m}), Err(e) => json!({"ok": false, "error": e}) }
            } else if bl.contains("hik") || bl.contains("hilook") {
                match crate::drivers::hikvision_isapi::get_ddns(&nvr.host, nvr.http_port, &nvr.username, &nvr.password).await {
                    Ok(d) => json!({"ok": true, "ddns": d}),
                    Err(e) => json!({"ok": false, "error": e}),
                }
            } else {
                match crate::drivers::dahua_cgi::get_ddns(&nvr.host, nvr.http_port, &nvr.username, &nvr.password).await {
                    Ok(raw) => json!({"ok": true, "raw": raw}),
                    Err(e) => json!({"ok": false, "error": e}),
                }
            };
            let code = if payload["ok"].as_bool().unwrap_or(false) { "200 OK" } else { "400 Bad Request" };
            send_bytes(&mut stream, code, "application/json; charset=utf-8", payload.to_string().as_bytes()).await;
        }

        ("POST", "/api/field/nvr-xvr-mode") => {
            let v = serde_json::from_str::<Value>(&body).unwrap_or_default();
            let nvr_id = v["nvr_id"].as_str().unwrap_or("");
            let action = v["action"].as_str().unwrap_or("get");
            if action == "set" && !is_admin {
                let err = json!({"ok": false, "error": "ADMIN_REQUIRED", "message": "Cần quyền Admin để đổi chế độ XVR!"}).to_string();
                send_bytes(&mut stream, "403 Forbidden", "application/json; charset=utf-8", err.as_bytes()).await;
                return;
            }
            let Some(nvr) = db.list_nvrs().unwrap_or_default().into_iter().find(|n| n.id == nvr_id) else {
                let out = json!({"ok": false, "error": "Không tìm thấy đầu thu"}).to_string();
                send_bytes(&mut stream, "404 Not Found", "application/json; charset=utf-8", out.as_bytes()).await;
                return;
            };
            let payload = if action == "set" {
                let ch = v["channel"].as_u64().unwrap_or(1).max(1) as u16;
                let mode = v["mode"].as_str().unwrap_or("IP");
                if let Ok(prev_list) = crate::drivers::dahua_cgi::get_xvr_channel_types(&nvr.host, nvr.http_port, &nvr.username, &nvr.password).await {
                    if let Some((_, prev_mode)) = prev_list.into_iter().find(|(c, _)| *c == ch) {
                        save_config_snapshot(&db, "nvr_xvr_mode", &nvr.id, &nvr.host, ch, json!({"mode": prev_mode}), &format!("CH{ch}: {prev_mode} → {mode}"));
                    }
                }
                let res = crate::drivers::dahua_cgi::set_xvr_channel_type(&nvr.host, nvr.http_port, &nvr.username, &nvr.password, ch, mode).await;
                record_audit(&db, "nvr_xvr_mode", &format!("{}:CH{}", nvr.host, ch), res.is_ok(), mode);
                match res {
                    Ok(m) => json!({"ok": true, "message": m}),
                    Err(e) => json!({"ok": false, "error": e}),
                }
            } else {
                match crate::drivers::dahua_cgi::get_xvr_channel_types(&nvr.host, nvr.http_port, &nvr.username, &nvr.password).await {
                    Ok(chs) => json!({"ok": true, "channels": chs}),
                    Err(e) => json!({"ok": false, "error": e}),
                }
            };
            let code = if payload["ok"].as_bool().unwrap_or(false) { "200 OK" } else { "400 Bad Request" };
            send_bytes(&mut stream, code, "application/json; charset=utf-8", payload.to_string().as_bytes()).await;
        }

        ("POST", "/api/field/switch-overview") => {
            let v = serde_json::from_str::<Value>(&body).unwrap_or_default();
            let switch_id = v["switch_id"].as_str().unwrap_or("");
            let switches: Vec<PoeSwitchDevice> = db.get_kv("poe_switches");
            let Some(sw) = switches.into_iter().find(|x| x.id == switch_id) else {
                let out = json!({"ok": false, "error": "Không tìm thấy Switch PoE"}).to_string();
                send_bytes(&mut stream, "404 Not Found", "application/json; charset=utf-8", out.as_bytes()).await;
                return;
            };
            match crate::drivers::dahua_ts_switch::DahuaTsSwitchClient::login(
                &sw.ip, sw.http_port, sw.use_https, &sw.username, &sw.password,
            ).await {
                Ok(cli) => {
                    let ov = cli.get_switch_overview().await;
                    cli.logout().await;
                    match ov {
                        Ok(info) => {
                            let out = json!({"ok": true, "overview": info}).to_string();
                            send_bytes(&mut stream, "200 OK", "application/json; charset=utf-8", out.as_bytes()).await;
                        }
                        Err(e) => {
                            let out = json!({"ok": false, "error": e}).to_string();
                            send_bytes(&mut stream, "400 Bad Request", "application/json; charset=utf-8", out.as_bytes()).await;
                        }
                    }
                }
                Err(e) => {
                    let out = json!({"ok": false, "error": e}).to_string();
                    send_bytes(&mut stream, "400 Bad Request", "application/json; charset=utf-8", out.as_bytes()).await;
                }
            }
        }

        ("GET", "/api/field/audit-logs") => {
            let logs: Vec<Value> = db.get_kv("audit_logs");
            let out = json!({"ok": true, "logs": logs}).to_string();
            send_bytes(&mut stream, "200 OK", "application/json; charset=utf-8", out.as_bytes()).await;
        }

        ("POST", "/api/field/ip-check") => {
            let v = serde_json::from_str::<Value>(&body).unwrap_or_default();
            let ip = v["ip"].as_str().unwrap_or("").trim().to_string();
            if ip.is_empty() {
                let out = json!({"ok": false, "error": "Thiếu địa chỉ IP"}).to_string();
                send_bytes(&mut stream, "400 Bad Request", "application/json; charset=utf-8", out.as_bytes()).await;
                return;
            }
            let ip_c = ip.clone();
            let report = field_tools::scan_cctv_ports(ip_c).await;
            match report {
                Ok(rep) => {
                    let any_open = rep.ports.iter().any(|p| p.open);
                    let out = json!({"ok": true, "ip": ip, "in_use": any_open, "report": rep}).to_string();
                    send_bytes(&mut stream, "200 OK", "application/json; charset=utf-8", out.as_bytes()).await;
                }
                Err(e) => {
                    let out = json!({"ok": false, "error": e}).to_string();
                    send_bytes(&mut stream, "400 Bad Request", "application/json; charset=utf-8", out.as_bytes()).await;
                }
            }
        }

        ("POST", "/api/field/nvr-osd") => {
            let v = serde_json::from_str::<Value>(&body).unwrap_or_default();
            let nvr_id = v["nvr_id"].as_str().unwrap_or("");
            let ch = v["channel"].as_u64().unwrap_or(1).max(1) as u16;
            let name = v["name"].as_str().unwrap_or("").trim();
            let Some(nvr) = db.list_nvrs().unwrap_or_default().into_iter().find(|n| n.id == nvr_id) else {
                let out = json!({"ok": false, "error": "Không tìm thấy đầu thu"}).to_string();
                send_bytes(&mut stream, "404 Not Found", "application/json; charset=utf-8", out.as_bytes()).await;
                return;
            };
            let bl = nvr.brand.to_lowercase();
            let res = if bl.contains("hik") || bl.contains("hilook") {
                crate::drivers::hikvision_isapi::set_channel_name(&nvr.host, nvr.http_port, &nvr.username, &nvr.password, ch, name).await
            } else {
                crate::drivers::dahua_cgi::set_channel_title(&nvr.host, nvr.http_port, &nvr.username, &nvr.password, ch, name).await
            };
            record_audit(&db, "nvr_osd", &format!("{}:CH{}", nvr.host, ch), res.is_ok(), name);
            match res {
                Ok(msg) => {
                    let out = json!({"ok": true, "message": msg}).to_string();
                    send_bytes(&mut stream, "200 OK", "application/json; charset=utf-8", out.as_bytes()).await;
                }
                Err(e) => {
                    let out = json!({"ok": false, "error": e}).to_string();
                    send_bytes(&mut stream, "400 Bad Request", "application/json; charset=utf-8", out.as_bytes()).await;
                }
            }
        }

        ("POST", "/api/field/nvr-p2p") => {
            let v = serde_json::from_str::<Value>(&body).unwrap_or_default();
            let nvr_id = v["nvr_id"].as_str().unwrap_or("");
            let Some(nvr) = db.list_nvrs().unwrap_or_default().into_iter().find(|n| n.id == nvr_id) else {
                let out = json!({"ok": false, "error": "Không tìm thấy đầu thu"}).to_string();
                send_bytes(&mut stream, "404 Not Found", "application/json; charset=utf-8", out.as_bytes()).await;
                return;
            };
            let bl = nvr.brand.to_lowercase();
            let payload = if bl.contains("hik") || bl.contains("hilook") {
                match crate::drivers::hikvision_isapi::get_p2p_status(&nvr.host, nvr.http_port, &nvr.username, &nvr.password).await {
                    Ok(p) => json!({"ok": true, "p2p": p}),
                    Err(e) => json!({"ok": false, "error": e}),
                }
            } else {
                match crate::drivers::dahua_cgi::get_p2p_status(&nvr.host, nvr.http_port, &nvr.username, &nvr.password).await {
                    Ok(raw) => json!({"ok": true, "raw": raw}),
                    Err(e) => json!({"ok": false, "error": e}),
                }
            };
            let code = if payload["ok"].as_bool().unwrap_or(false) { "200 OK" } else { "400 Bad Request" };
            send_bytes(&mut stream, code, "application/json; charset=utf-8", payload.to_string().as_bytes()).await;
        }

        ("POST", "/api/field/switch-poe-ports") => {
            let v = serde_json::from_str::<Value>(&body).unwrap_or_default();
            let switch_id = v["switch_id"].as_str().unwrap_or("");
            let switches: Vec<PoeSwitchDevice> = db.get_kv("poe_switches");
            let Some(sw) = switches.into_iter().find(|x| x.id == switch_id) else {
                let out = json!({"ok": false, "error": "Không tìm thấy Switch PoE"}).to_string();
                send_bytes(&mut stream, "404 Not Found", "application/json; charset=utf-8", out.as_bytes()).await;
                return;
            };
            match crate::drivers::dahua_ts_switch::DahuaTsSwitchClient::login(
                &sw.ip, sw.http_port, sw.use_https, &sw.username, &sw.password,
            ).await {
                Ok(cli) => {
                    let cfg = cli.get_poe_port_cfg(0, 32).await.ok().map(|f| f.payload);
                    let pwr = cli.get_port_poe_power(0, 32).await.ok().map(|f| f.payload);
                    let info = cli.get_port_info(0, 32).await.ok().map(|f| f.payload);
                    cli.logout().await;
                    let out = json!({"ok": true, "poe_cfg": cfg, "poe_power": pwr, "port_info": info}).to_string();
                    send_bytes(&mut stream, "200 OK", "application/json; charset=utf-8", out.as_bytes()).await;
                }
                Err(e) => {
                    let out = json!({"ok": false, "error": e}).to_string();
                    send_bytes(&mut stream, "400 Bad Request", "application/json; charset=utf-8", out.as_bytes()).await;
                }
            }
        }

        ("GET", "/api/field/poe-watchdog") => {
            let rules: Vec<crate::models::PoeWatchdogRule> = db.get_kv("poe_watchdog_rules");
            let states = field_tools::get_watchdog_states();
            let out = json!({"ok": true, "rules": rules, "states": states}).to_string();
            send_bytes(&mut stream, "200 OK", "application/json; charset=utf-8", out.as_bytes()).await;
        }

        ("POST", "/api/field/poe-watchdog") => {
            let v = serde_json::from_str::<Value>(&body).unwrap_or_default();
            if v["action"].as_str() == Some("run_now") {
                let evs = field_tools::run_poe_watchdog_tick(&db).await;
                let out = json!({"ok": true, "events": evs}).to_string();
                send_bytes(&mut stream, "200 OK", "application/json; charset=utf-8", out.as_bytes()).await;
            } else if let Ok(rules) = serde_json::from_value::<Vec<crate::models::PoeWatchdogRule>>(v["rules"].clone()) {
                let res = db.set_kv("poe_watchdog_rules", &rules);
                record_audit(&db, "poe_watchdog_save", &format!("{} rules", rules.len()), res.is_ok(), "");
                match res {
                    Ok(_) => {
                        let out = json!({"ok": true, "count": rules.len(), "message": "Đã lưu cấu hình Auto-Watchdog PoE"}).to_string();
                        send_bytes(&mut stream, "200 OK", "application/json; charset=utf-8", out.as_bytes()).await;
                    }
                    Err(e) => {
                        let out = json!({"ok": false, "error": e}).to_string();
                        send_bytes(&mut stream, "500 Internal Server Error", "application/json; charset=utf-8", out.as_bytes()).await;
                    }
                }
            } else {
                let out = json!({"ok": false, "error": "Payload rules không hợp lệ"}).to_string();
                send_bytes(&mut stream, "400 Bad Request", "application/json; charset=utf-8", out.as_bytes()).await;
            }
        }

        ("POST", "/api/field/nvr-buzzer") => {
            let v = serde_json::from_str::<Value>(&body).unwrap_or_default();
            let nvr_id = v["nvr_id"].as_str().unwrap_or("");
            let Some(nvr) = db.list_nvrs().unwrap_or_default().into_iter().find(|n| n.id == nvr_id) else {
                let out = json!({"ok": false, "error": "Không tìm thấy đầu thu"}).to_string();
                send_bytes(&mut stream, "404 Not Found", "application/json; charset=utf-8", out.as_bytes()).await;
                return;
            };
            let bl = nvr.brand.to_lowercase();
            let res = if bl.contains("hik") || bl.contains("hilook") || bl.contains("ezviz") {
                crate::drivers::hikvision_isapi::mute_buzzer(&nvr.host, nvr.http_port, &nvr.username, &nvr.password).await
            } else if bl.contains("xmeye") || bl.contains("dvrip") || bl.contains("icsee") {
                let h = nvr.host.clone();
                let u = nvr.username.clone();
                let p = nvr.password.clone();
                let port = nvr.server_port;
                tokio::task::spawn_blocking(move || crate::drivers::dvrip::mute_buzzer_sync(&h, port, &u, &p))
                    .await
                    .unwrap_or_else(|e| Err(e.to_string()))
            } else {
                crate::drivers::dahua_cgi::mute_buzzer(&nvr.host, nvr.http_port, &nvr.username, &nvr.password).await
            };
            record_audit(&db, "nvr_buzzer_mute", &nvr.host, res.is_ok(), "");
            let payload = match res {
                Ok(m) => json!({"ok": true, "message": m}),
                Err(e) => json!({"ok": false, "error": e}),
            };
            let code = if payload["ok"].as_bool().unwrap_or(false) { "200 OK" } else { "400 Bad Request" };
            send_bytes(&mut stream, code, "application/json; charset=utf-8", payload.to_string().as_bytes()).await;
        }

        ("POST", "/api/field/nvr-logs") => {
            let v = serde_json::from_str::<Value>(&body).unwrap_or_default();
            let nvr_id = v["nvr_id"].as_str().unwrap_or("");
            let max_n = v["max"].as_u64().unwrap_or(20).clamp(1, 50) as u16;
            let Some(nvr) = db.list_nvrs().unwrap_or_default().into_iter().find(|n| n.id == nvr_id) else {
                let out = json!({"ok": false, "error": "Không tìm thấy đầu thu"}).to_string();
                send_bytes(&mut stream, "404 Not Found", "application/json; charset=utf-8", out.as_bytes()).await;
                return;
            };
            let bl = nvr.brand.to_lowercase();
            let payload = if bl.contains("hik") || bl.contains("hilook") || bl.contains("ezviz") {
                match crate::drivers::hikvision_isapi::get_system_logs(&nvr.host, nvr.http_port, &nvr.username, &nvr.password, max_n).await {
                    Ok(logs) => json!({"ok": true, "logs": logs}),
                    Err(e) => json!({"ok": false, "error": e}),
                }
            } else if bl.contains("xmeye") || bl.contains("dvrip") || bl.contains("icsee") {
                let h = nvr.host.clone();
                let u = nvr.username.clone();
                let p = nvr.password.clone();
                let port = nvr.server_port;
                match tokio::task::spawn_blocking(move || crate::drivers::dvrip::get_system_logs_sync(&h, port, &u, &p)).await.unwrap_or_else(|e| Err(e.to_string())) {
                    Ok(raw) => json!({"ok": true, "raw": raw}),
                    Err(e) => json!({"ok": false, "error": e}),
                }
            } else {
                match crate::drivers::dahua_cgi::get_system_logs(&nvr.host, nvr.http_port, &nvr.username, &nvr.password, max_n).await {
                    Ok(raw) => json!({"ok": true, "raw": raw}),
                    Err(e) => json!({"ok": false, "error": e}),
                }
            };
            let code = if payload["ok"].as_bool().unwrap_or(false) { "200 OK" } else { "400 Bad Request" };
            send_bytes(&mut stream, code, "application/json; charset=utf-8", payload.to_string().as_bytes()).await;
        }

        ("POST", "/api/field/nvr-encode") => {
            let v = serde_json::from_str::<Value>(&body).unwrap_or_default();
            let nvr_id = v["nvr_id"].as_str().unwrap_or("");
            let action = v["action"].as_str().unwrap_or("get");
            let ch = v["channel"].as_u64().unwrap_or(1).max(1) as u16;
            if action == "set" && !is_admin {
                let err = json!({"ok": false, "error": "ADMIN_REQUIRED", "message": "Cần quyền Admin để thay đổi Encode!"}).to_string();
                send_bytes(&mut stream, "403 Forbidden", "application/json; charset=utf-8", err.as_bytes()).await;
                return;
            }
            let Some(nvr) = db.list_nvrs().unwrap_or_default().into_iter().find(|n| n.id == nvr_id) else {
                let out = json!({"ok": false, "error": "Không tìm thấy đầu thu"}).to_string();
                send_bytes(&mut stream, "404 Not Found", "application/json; charset=utf-8", out.as_bytes()).await;
                return;
            };
            let bl = nvr.brand.to_lowercase();
            let payload = if action == "set" {
                let codec = v["codec"].as_str();
                let br = v["bitrate_kbps"].as_u64().map(|x| x as u32);
                if bl.contains("hik") || bl.contains("hilook") {
                    if let Ok(prev) = crate::drivers::hikvision_isapi::get_encode_config(&nvr.host, nvr.http_port, &nvr.username, &nvr.password, ch).await {
                        save_config_snapshot(&db, "nvr_encode", &nvr.id, &nvr.host, ch, prev, &format!("Trước khi đổi Encode CH{ch}"));
                    }
                    match crate::drivers::hikvision_isapi::set_encode_config(&nvr.host, nvr.http_port, &nvr.username, &nvr.password, ch, codec, br).await {
                        Ok(m) => { record_audit(&db, "nvr_encode_set", &format!("{}:CH{ch}", nvr.host), true, ""); json!({"ok": true, "message": m}) }
                        Err(e) => { record_audit(&db, "nvr_encode_set", &format!("{}:CH{ch}", nvr.host), false, &e); json!({"ok": false, "error": e}) }
                    }
                } else {
                    match crate::drivers::dahua_cgi::set_encode_config(&nvr.host, nvr.http_port, &nvr.username, &nvr.password, ch, codec, br).await {
                        Ok(m) => { record_audit(&db, "nvr_encode_set", &format!("{}:CH{ch}", nvr.host), true, ""); json!({"ok": true, "message": m}) }
                        Err(e) => { record_audit(&db, "nvr_encode_set", &format!("{}:CH{ch}", nvr.host), false, &e); json!({"ok": false, "error": e}) }
                    }
                }
            } else if bl.contains("hik") || bl.contains("hilook") {
                match crate::drivers::hikvision_isapi::get_encode_config(&nvr.host, nvr.http_port, &nvr.username, &nvr.password, ch).await {
                    Ok(enc) => json!({"ok": true, "encode": enc}),
                    Err(e) => json!({"ok": false, "error": e}),
                }
            } else if bl.contains("xmeye") || bl.contains("dvrip") || bl.contains("icsee") {
                let h = nvr.host.clone();
                let u = nvr.username.clone();
                let p = nvr.password.clone();
                let port = nvr.server_port;
                match tokio::task::spawn_blocking(move || crate::drivers::dvrip::get_encode_sync(&h, port, &u, &p)).await.unwrap_or_else(|e| Err(e.to_string())) {
                    Ok(raw) => json!({"ok": true, "raw": raw}),
                    Err(e) => json!({"ok": false, "error": e}),
                }
            } else {
                match crate::drivers::dahua_cgi::get_encode_config(&nvr.host, nvr.http_port, &nvr.username, &nvr.password, ch).await {
                    Ok(raw) => json!({"ok": true, "raw": raw}),
                    Err(e) => json!({"ok": false, "error": e}),
                }
            };
            let code = if payload["ok"].as_bool().unwrap_or(false) { "200 OK" } else { "400 Bad Request" };
            send_bytes(&mut stream, code, "application/json; charset=utf-8", payload.to_string().as_bytes()).await;
        }

        ("POST", "/api/field/nvr-users") => {
            let v = serde_json::from_str::<Value>(&body).unwrap_or_default();
            let nvr_id = v["nvr_id"].as_str().unwrap_or("");
            let Some(nvr) = db.list_nvrs().unwrap_or_default().into_iter().find(|n| n.id == nvr_id) else {
                let out = json!({"ok": false, "error": "Không tìm thấy đầu thu"}).to_string();
                send_bytes(&mut stream, "404 Not Found", "application/json; charset=utf-8", out.as_bytes()).await;
                return;
            };
            let bl = nvr.brand.to_lowercase();
            let payload = if bl.contains("hik") || bl.contains("hilook") {
                match crate::drivers::hikvision_isapi::get_users(&nvr.host, nvr.http_port, &nvr.username, &nvr.password).await {
                    Ok(users) => json!({"ok": true, "users": users}),
                    Err(e) => json!({"ok": false, "error": e}),
                }
            } else {
                match crate::drivers::dahua_cgi::get_users(&nvr.host, nvr.http_port, &nvr.username, &nvr.password).await {
                    Ok(raw) => json!({"ok": true, "raw": raw}),
                    Err(e) => json!({"ok": false, "error": e}),
                }
            };
            let code = if payload["ok"].as_bool().unwrap_or(false) { "200 OK" } else { "400 Bad Request" };
            send_bytes(&mut stream, code, "application/json; charset=utf-8", payload.to_string().as_bytes()).await;
        }

        ("POST", "/api/field/nvr-backup") => {
            let v = serde_json::from_str::<Value>(&body).unwrap_or_default();
            let nvr_id = v["nvr_id"].as_str().unwrap_or("");
            let Some(nvr) = db.list_nvrs().unwrap_or_default().into_iter().find(|n| n.id == nvr_id) else {
                let out = json!({"ok": false, "error": "Không tìm thấy đầu thu"}).to_string();
                send_bytes(&mut stream, "404 Not Found", "application/json; charset=utf-8", out.as_bytes()).await;
                return;
            };
            let bl = nvr.brand.to_lowercase();
            let res = if bl.contains("hik") || bl.contains("hilook") {
                crate::drivers::hikvision_isapi::backup_config(&nvr.host, nvr.http_port, &nvr.username, &nvr.password).await.map(|b| ("xml_bin", b))
            } else {
                crate::drivers::dahua_cgi::backup_config(&nvr.host, nvr.http_port, &nvr.username, &nvr.password).await.map(|b| ("txt", b))
            };
            record_audit(&db, "nvr_backup", &nvr.host, res.is_ok(), "");
            match res {
                Ok((ext, bytes)) => {
                    use base64::Engine;
                    let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
                    let fname = format!("backup_{}_{}.{}", nvr.host.replace('.', "_"), chrono::Local::now().format("%Y%m%d_%H%M%S"), ext);
                    let out = json!({"ok": true, "filename": fname, "size_bytes": bytes.len(), "data_base64": b64}).to_string();
                    send_bytes(&mut stream, "200 OK", "application/json; charset=utf-8", out.as_bytes()).await;
                }
                Err(e) => {
                    let out = json!({"ok": false, "error": e}).to_string();
                    send_bytes(&mut stream, "400 Bad Request", "application/json; charset=utf-8", out.as_bytes()).await;
                }
            }
        }

        ("POST", "/api/field/nvr-cmos-check") => {
            let v = serde_json::from_str::<Value>(&body).unwrap_or_default();
            let nvr_id = v["nvr_id"].as_str().filter(|s| !s.is_empty());
            let results = field_tools::check_and_heal_nvr_clock(&db, nvr_id).await;
            let out = json!({"ok": true, "results": results}).to_string();
            send_bytes(&mut stream, "200 OK", "application/json; charset=utf-8", out.as_bytes()).await;
        }

        ("GET", "/api/field/topology") => {
            let links: Vec<crate::models::TopologyLink> = db.get_kv("topology_links");
            let out = json!({"ok": true, "links": links}).to_string();
            send_bytes(&mut stream, "200 OK", "application/json; charset=utf-8", out.as_bytes()).await;
        }

        ("POST", "/api/field/topology") => {
            let v = serde_json::from_str::<Value>(&body).unwrap_or_default();
            let mut links: Vec<crate::models::TopologyLink> = db.get_kv("topology_links");
            if v["action"].as_str() == Some("delete") {
                let cam_id = v["camera_id"].as_str().unwrap_or("");
                links.retain(|l| l.camera_id != cam_id);
                let _ = db.set_kv("topology_links", &links);
                record_audit(&db, "topology_delete", cam_id, true, "");
                let out = json!({"ok": true, "links": links}).to_string();
                send_bytes(&mut stream, "200 OK", "application/json; charset=utf-8", out.as_bytes()).await;
            } else if let Ok(mut link) = serde_json::from_value::<crate::models::TopologyLink>(v["link"].clone()) {
                if link.camera_id.trim().is_empty() {
                    let out = json!({"ok": false, "error": "Thiếu camera_id"}).to_string();
                    send_bytes(&mut stream, "400 Bad Request", "application/json; charset=utf-8", out.as_bytes()).await;
                    return;
                }
                link.updated_at = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
                links.retain(|l| l.camera_id != link.camera_id);
                links.push(link.clone());
                let _ = db.set_kv("topology_links", &links);
                record_audit(&db, "topology_save", &link.camera_id, true, &format!("SW {}:P{} / NVR {}:CH{}", link.switch_id, link.switch_port, link.nvr_id, link.nvr_channel));
                let out = json!({"ok": true, "link": link, "links": links}).to_string();
                send_bytes(&mut stream, "200 OK", "application/json; charset=utf-8", out.as_bytes()).await;
            } else {
                let out = json!({"ok": false, "error": "Payload topology link không hợp lệ"}).to_string();
                send_bytes(&mut stream, "400 Bad Request", "application/json; charset=utf-8", out.as_bytes()).await;
            }
        }

        ("GET", "/api/field/snapshots") => {
            let snaps: Vec<crate::models::ConfigSnapshot> = db.get_kv("config_snapshots");
            let out = json!({"ok": true, "snapshots": snaps}).to_string();
            send_bytes(&mut stream, "200 OK", "application/json; charset=utf-8", out.as_bytes()).await;
        }

        ("POST", "/api/field/rollback") => {
            let v = serde_json::from_str::<Value>(&body).unwrap_or_default();
            let snap_id = v["id"].as_str().unwrap_or("");
            let snaps: Vec<crate::models::ConfigSnapshot> = db.get_kv("config_snapshots");
            let Some(snap) = snaps.into_iter().find(|s| s.id == snap_id) else {
                let out = json!({"ok": false, "error": "Không tìm thấy snapshot cấu hình"}).to_string();
                send_bytes(&mut stream, "404 Not Found", "application/json; charset=utf-8", out.as_bytes()).await;
                return;
            };
            let Some(nvr) = db.list_nvrs().unwrap_or_default().into_iter().find(|n| n.id == snap.target_id) else {
                let out = json!({"ok": false, "error": "Không tìm thấy thiết bị đích của snapshot"}).to_string();
                send_bytes(&mut stream, "404 Not Found", "application/json; charset=utf-8", out.as_bytes()).await;
                return;
            };
            let bl = nvr.brand.to_lowercase();
            let res: Result<String, String> = match snap.kind.as_str() {
                "nvr_xvr_mode" => {
                    let mode = snap.prev_value["mode"].as_str().unwrap_or("Auto");
                    crate::drivers::dahua_cgi::set_xvr_channel_type(&nvr.host, nvr.http_port, &nvr.username, &nvr.password, snap.channel, mode).await
                }
                "nvr_ddns" => {
                    let en = snap.prev_value["enabled"].as_bool().unwrap_or(false);
                    let prov = snap.prev_value["provider"].as_str().unwrap_or("NO-IP");
                    let host = snap.prev_value["hostname"].as_str().unwrap_or("");
                    let u = snap.prev_value["username"].as_str().unwrap_or("");
                    if bl.contains("hik") || bl.contains("hilook") {
                        crate::drivers::hikvision_isapi::set_ddns(&nvr.host, nvr.http_port, &nvr.username, &nvr.password, en, prov, host, u, "").await
                    } else {
                        crate::drivers::dahua_cgi::set_ddns(&nvr.host, nvr.http_port, &nvr.username, &nvr.password, en, prov, host, u, "").await
                    }
                }
                "nvr_encode" => {
                    let codec = snap.prev_value["codec"].as_str();
                    let br = snap.prev_value["bitrate_kbps"].as_u64().map(|x| x as u32);
                    if bl.contains("hik") || bl.contains("hilook") {
                        crate::drivers::hikvision_isapi::set_encode_config(&nvr.host, nvr.http_port, &nvr.username, &nvr.password, snap.channel, codec, br).await
                    } else {
                        crate::drivers::dahua_cgi::set_encode_config(&nvr.host, nvr.http_port, &nvr.username, &nvr.password, snap.channel, codec, br).await
                    }
                }
                "nvr_ntp" => {
                    let host = snap.prev_value["ntp_host"].as_str().unwrap_or("vn.pool.ntp.org");
                    let port = snap.prev_value["ntp_port"].as_u64().unwrap_or(123) as u16;
                    let iv = snap.prev_value["interval_min"].as_u64().unwrap_or(60) as u32;
                    if bl.contains("hik") || bl.contains("hilook") {
                        crate::drivers::hikvision_isapi::set_ntp_config(&nvr.host, nvr.http_port, &nvr.username, &nvr.password, host, port, iv, "CST-7:00:00").await
                    } else {
                        crate::drivers::dahua_cgi::set_ntp_config(&nvr.host, nvr.http_port, &nvr.username, &nvr.password, host, port, iv).await
                    }
                }
                other => Err(format!("Chưa hỗ trợ rollback loại '{other}'")),
            };
            record_audit(&db, "config_rollback", &format!("{}:{}", snap.target_host, snap.kind), res.is_ok(), &snap.id);
            match res {
                Ok(m) => {
                    let out = json!({"ok": true, "message": format!("Rollback thành công: {m}")}).to_string();
                    send_bytes(&mut stream, "200 OK", "application/json; charset=utf-8", out.as_bytes()).await;
                }
                Err(e) => {
                    let out = json!({"ok": false, "error": e}).to_string();
                    send_bytes(&mut stream, "400 Bad Request", "application/json; charset=utf-8", out.as_bytes()).await;
                }
            }
        }

        _ => {
            send_bytes(&mut stream, "404 Not Found", "text/plain", b"Not Found").await;
        }
    }
}

static SESSION_MAP: std::sync::OnceLock<std::sync::Mutex<HashMap<String, (String, u64)>>> = std::sync::OnceLock::new();

fn epoch_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn create_session(role: &str) -> String {
    let tok = format!("{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple());
    let exp = epoch_now() + 86400;
    let map = SESSION_MAP.get_or_init(|| std::sync::Mutex::new(HashMap::new()));
    if let Ok(mut guard) = map.lock() {
        let now = epoch_now();
        guard.retain(|_, (_, e)| *e > now);
        guard.insert(tok.clone(), (role.to_string(), exp));
    }
    tok
}

fn lookup_session_role(tok: &str) -> Option<String> {
    let map = SESSION_MAP.get_or_init(|| std::sync::Mutex::new(HashMap::new()));
    let mut guard = map.lock().ok()?;
    let now = epoch_now();
    if let Some((role, exp)) = guard.get(tok) {
        if *exp > now {
            return Some(role.clone());
        }
        guard.remove(tok);
    }
    None
}

fn revoke_session(tok: &str) {
    if let Some(map) = SESSION_MAP.get() {
        if let Ok(mut guard) = map.lock() {
            guard.remove(tok);
        }
    }
}

fn extract_session_token(headers: &HashMap<String, String>) -> Option<String> {
    if let Some(auth) = headers.get("authorization") {
        if let Some(t) = auth.strip_prefix("Bearer ").or_else(|| auth.strip_prefix("bearer ")) {
            let trimmed = t.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    if let Some(t) = headers.get("x-session-token") {
        let trimmed = t.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    if let Some(cookie) = headers.get("cookie") {
        for part in cookie.split(';') {
            let p = part.trim();
            if let Some(val) = p.strip_prefix("cctv_session=") {
                if !val.trim().is_empty() {
                    return Some(val.trim().to_string());
                }
            }
        }
    }
    None
}

async fn send_bytes_with_cookie(
    stream: &mut tokio::net::TcpStream,
    status: &str,
    content_type: &str,
    body: &[u8],
    set_cookie: Option<&str>,
) {
    let cookie_hdr = set_cookie
        .map(|c| format!("Set-Cookie: {c}\r\n"))
        .unwrap_or_default();
    let header = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\n{cookie_hdr}Cache-Control: no-store\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(header.as_bytes()).await;
    let _ = stream.write_all(body).await;
}

fn save_config_snapshot(
    db: &Database,
    kind: &str,
    target_id: &str,
    target_host: &str,
    channel: u16,
    prev_value: Value,
    summary: &str,
) {
    let mut snaps: Vec<crate::models::ConfigSnapshot> = db.get_kv("config_snapshots");
    snaps.insert(
        0,
        crate::models::ConfigSnapshot {
            id: uuid::Uuid::new_v4().simple().to_string()[..12].to_string(),
            ts: chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
            kind: kind.to_string(),
            target_id: target_id.to_string(),
            target_host: target_host.to_string(),
            channel,
            prev_value,
            summary: summary.chars().take(120).collect(),
        },
    );
    if snaps.len() > 50 {
        snaps.truncate(50);
    }
    let _ = db.set_kv("config_snapshots", &snaps);
}

static PIN_FAIL_MAP: std::sync::OnceLock<std::sync::Mutex<HashMap<String, (u32, std::time::Instant)>>> = std::sync::OnceLock::new();

fn is_pin_rate_limited(ip: &str) -> bool {
    let map = PIN_FAIL_MAP.get_or_init(|| std::sync::Mutex::new(HashMap::new()));
    if let Ok(mut guard) = map.lock() {
        if let Some((cnt, first)) = guard.get(ip).copied() {
            if first.elapsed().as_secs() > 60 {
                guard.remove(ip);
                return false;
            }
            return cnt >= 8;
        }
    }
    false
}

fn record_pin_failure(ip: &str) {
    let map = PIN_FAIL_MAP.get_or_init(|| std::sync::Mutex::new(HashMap::new()));
    if let Ok(mut guard) = map.lock() {
        let entry = guard.entry(ip.to_string()).or_insert((0, std::time::Instant::now()));
        if entry.1.elapsed().as_secs() > 60 {
            *entry = (1, std::time::Instant::now());
        } else {
            entry.0 += 1;
        }
    }
}

fn clear_pin_failure(ip: &str) {
    if let Some(map) = PIN_FAIL_MAP.get() {
        if let Ok(mut guard) = map.lock() {
            guard.remove(ip);
        }
    }
}

fn record_audit(db: &Database, action: &str, target: &str, ok: bool, detail: &str) {
    let mut logs: Vec<Value> = db.get_kv("audit_logs");
    logs.insert(0, json!({
        "ts": chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        "action": action,
        "target": target,
        "ok": ok,
        "detail": detail.chars().take(160).collect::<String>()
    }));
    if logs.len() > 200 {
        logs.truncate(200);
    }
    let _ = db.set_kv("audit_logs", &logs);
}

async fn send_bytes(stream: &mut tokio::net::TcpStream, status: &str, content_type: &str, body: &[u8]) {
    let header = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(header.as_bytes()).await;
    let _ = stream.write_all(body).await;
}

fn parse_query(q: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for pair in q.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            map.insert(k.to_string(), v.to_string());
        }
    }
    map
}

const WEB_APP_HTML: &str = r##"<!doctype html>
<html lang="vi">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width,initial-scale=1,maximum-scale=1,user-scalable=no" />
  <meta name="theme-color" content="#141922" />
  <meta name="apple-mobile-web-app-capable" content="yes" />
  <meta name="apple-mobile-web-app-status-bar-style" content="black-translucent" />
  <meta name="apple-mobile-web-app-title" content="CCTV Manager" />
  <link rel="icon" href="/icon.png" type="image/png" />
  <link rel="apple-touch-icon" href="/icon.png" />
  <link rel="manifest" href="/manifest.json" />
  <title>CCTV Manager · Mobile PWA &amp; KTV</title>
  <style>
    :root {
      --bg:#f3f7fd; --bg2:#eaf1fb; --header:#ffffff; --card:#ffffff; --item-bg:#f4f8fd;
      --border:#d9e5f5; --text:#1e293b; --muted:#64748b;
      --gold:#2563eb; --gold-hi:#3b82f6; --gold-soft:#eff6ff; --gold-border:#bfdbfe;
      --icon-ink:#2563eb; --icon-gold:#06b6d4;
      --btn-pri-text:#ffffff; --green:#059669; --green-soft:rgba(16,185,129,.12); --danger:#ef4444;
    }
    html.dark {
      --bg:#080d18; --bg2:#0d1526; --header:#0c1425; --card:#101a30; --item-bg:#13203b;
      --border:#1e3156; --text:#e2e8f0; --muted:#94a3b8;
      --gold:#38bdf8; --gold-hi:#2563eb; --gold-soft:#132242; --gold-border:#254073;
      --icon-ink:#38bdf8; --icon-gold:#22d3ee;
      --btn-pri-text:#ffffff; --green:#34d399; --green-soft:rgba(52,211,153,.14); --danger:#f87171;
    }
    .logo-dark { display:none; }
    .logo-light { display:block; }
    html.dark .logo-dark { display:block; }
    html.dark .logo-light { display:none; }
    * { box-sizing:border-box; margin:0; padding:0; font-family:Inter,Segoe UI,system-ui,-apple-system,sans-serif; -webkit-tap-highlight-color:transparent; }
    body { background:linear-gradient(180deg,var(--bg),var(--bg2)); color:var(--text); min-height:100vh; display:flex; flex-direction:column; padding-bottom:env(safe-area-inset-bottom); }
    header { position:sticky; top:0; z-index:25; background:var(--header); border-bottom:1px solid var(--border); padding:10px 14px; display:flex; flex-wrap:wrap; align-items:center; justify-content:space-between; gap:8px; }
    .brand { display:flex; align-items:center; gap:9px; font-weight:700; font-size:14px; letter-spacing:-.01em; }
    .controls { display:flex; flex-wrap:wrap; align-items:center; gap:6px; }
    .seg { display:inline-flex; background:var(--item-bg); border:1px solid var(--border); border-radius:11px; padding:2px; }
    button, select, input { font:inherit; color:inherit; }
    .btn { background:var(--card); border:1px solid var(--border); padding:6px 11px; border-radius:10px; font-size:12px; font-weight:600; cursor:pointer; transition:all .15s; }
    .btn:hover, .btn:active { border-color:var(--gold); }
    .btn.active, .btn.primary { background:linear-gradient(135deg,var(--gold-hi),var(--gold)); border-color:transparent; color:var(--btn-pri-text); font-weight:700; }
    .btn.sd { background:var(--gold-soft); border-color:var(--gold-border); color:var(--gold); font-weight:700; }
    .seg button { background:transparent; border:none; padding:5px 10px; border-radius:8px; font-size:11.5px; font-weight:700; cursor:pointer; color:var(--muted); transition:all .15s; }
    .seg button.active { background:linear-gradient(135deg,var(--gold-hi),var(--gold)); color:var(--btn-pri-text); }
    .seg button.active-sd { background:var(--gold-soft); color:var(--gold); border:1px solid var(--gold-border); }
    main { flex:1; padding:12px; display:grid; grid-template-columns:1fr 300px; gap:12px; min-height:0; }
    @media (max-width:960px) { main { grid-template-columns:1fr; padding-bottom:74px; } .field-wrap { padding-bottom:74px !important; } }
    .grid-wrap { display:grid; gap:10px; align-content:start; }
    .grid-1 { grid-template-columns:1fr; }
    .grid-4 { grid-template-columns:repeat(2,1fr); }
    .grid-9 { grid-template-columns:repeat(3,1fr); }
    @media (max-width:640px) { .grid-4, .grid-9 { grid-template-columns:1fr; } }
    .cell { position:relative; aspect-ratio:16/9; background:#090c12; border:1.5px solid var(--border); border-radius:14px; overflow:hidden; cursor:pointer; box-shadow:0 3px 12px rgba(0,0,0,.12); }
    .cell.selected { border-color:var(--gold); box-shadow:0 0 0 2px rgba(202,164,103,.32); }
    .cell video, .cell img { width:100%; height:100%; object-fit:contain; background:#000; display:block; }
    .osd { position:absolute; top:8px; left:8px; background:rgba(16,20,28,.76); backdrop-filter:blur(6px); color:#f3efe8; padding:3px 9px; border-radius:9px; font-size:11px; font-weight:600; display:flex; align-items:center; gap:6px; z-index:4; border:1px solid rgba(212,178,120,.25); }
    .dot { width:7px; height:7px; border-radius:50%; background:#34d399; }
    .tag { padding:1px 6px; border-radius:6px; font-size:10px; background:rgba(212,178,120,.22); color:#f0d49c; }
    .tag.hd { background:#c6a164; color:#14181f; font-weight:700; }
    .cell-tools { position:absolute; bottom:8px; right:8px; display:flex; gap:5px; z-index:4; }
    .cell-tools button { background:rgba(16,20,28,.78); border:1px solid rgba(212,178,120,.3); color:#f3efe8; border-radius:8px; padding:4px 9px; font-size:11px; cursor:pointer; }
    .panel { background:var(--card); border:1px solid var(--border); border-radius:16px; padding:14px; display:flex; flex-direction:column; gap:14px; height:fit-content; box-shadow:0 2px 12px rgba(45,36,20,.05); }
    .panel h3 { font-size:13px; color:var(--text); display:flex; justify-content:space-between; align-items:center; }
    .ptz-pad { width:178px; height:178px; margin:0 auto; border-radius:50%; background:var(--item-bg); border:1.5px solid var(--gold-border); display:grid; grid-template-columns:repeat(3,1fr); grid-template-rows:repeat(3,1fr); place-items:center; padding:8px; }
    .ptz-pad button { width:42px; height:42px; border-radius:50%; border:1px solid var(--border); background:var(--card); color:var(--text); font-weight:700; cursor:pointer; touch-action:none; }
    .ptz-pad button:active { background:var(--gold); color:var(--btn-pri-text); border-color:var(--gold); }
    .ptz-pad .stop { background:linear-gradient(135deg,var(--gold-hi),var(--gold)); border-color:transparent; color:var(--btn-pri-text); }
    .presets { display:grid; grid-template-columns:repeat(4,1fr); gap:6px; }
    .cam-list { display:flex; flex-direction:column; gap:6px; max-height:220px; overflow:auto; }
    .cam-item { padding:8px 10px; border-radius:11px; background:var(--item-bg); border:1px solid var(--border); font-size:12px; display:flex; justify-content:space-between; align-items:center; cursor:pointer; }
    .cam-item.active { border-color:var(--gold); background:var(--gold-soft); color:var(--gold); font-weight:700; }
    .pin-overlay { position:fixed; inset:0; background:rgba(16,20,28,.88); backdrop-filter:blur(8px); display:none; align-items:center; justify-content:center; z-index:50; padding:16px; }
    .pin-box { background:var(--card); border:1px solid var(--gold-border); border-radius:18px; padding:22px; width:100%; max-width:340px; display:flex; flex-direction:column; gap:12px; }
    .pin-box input { background:var(--item-bg); border:1px solid var(--border); border-radius:10px; padding:10px 12px; font-size:14px; }
    .toast { position:fixed; bottom:74px; right:16px; left:auto; max-width:calc(100vw - 32px); background:var(--card); color:var(--text); border:1.5px solid var(--gold); padding:10px 14px; border-radius:12px; font-size:12px; font-weight:600; display:none; z-index:60; box-shadow:0 8px 24px rgba(0,0,0,.22); }
    .field-wrap { display:none; padding:12px; max-width:1080px; width:100%; margin:0 auto; gap:12px; flex-direction:column; }
    .field-grid { display:grid; grid-template-columns:repeat(auto-fit,minmax(290px,1fr)); gap:12px; }
    .fcard { background:var(--card); border:1px solid var(--border); border-radius:16px; padding:14px; display:flex; flex-direction:column; gap:10px; box-shadow:0 2px 10px rgba(45,36,20,.04); }
    .fcard h3 { font-size:13px; color:var(--gold); letter-spacing:.01em; display:flex; align-items:center; justify-content:space-between; gap:8px; }
    .h3t { display:inline-flex; align-items:center; gap:7px; }
    .ico { width:16px; height:16px; flex-shrink:0; display:inline-block; vertical-align:-3px; }
    .ico-lg { width:20px; height:20px; flex-shrink:0; display:block; }
    .btn-ico { display:inline-flex; align-items:center; justify-content:center; gap:5px; }
    .frow { display:flex; gap:6px; flex-wrap:wrap; align-items:center; }
    .finp { background:var(--item-bg); border:1px solid var(--border); border-radius:10px; padding:8px 10px; font-size:12.5px; flex:1; min-width:90px; }
    .finp:focus { outline:none; border-color:var(--gold); }
    .ports-grid { display:grid; grid-template-columns:repeat(auto-fill,minmax(70px,1fr)); gap:6px; }
    .pbtn { background:var(--item-bg); border:1px solid var(--border); border-radius:9px; padding:7px 6px; font-size:10.5px; text-align:left; cursor:pointer; }
    .pbtn.used { border-color:var(--gold); background:var(--gold-soft); }
    .pbtn:active { background:var(--gold); color:var(--btn-pri-text); }
    .mono { font-family:ui-monospace,Consolas,monospace; font-size:11.5px; color:var(--muted); white-space:pre-wrap; }
    .lux-item { background:var(--item-bg); border:1px solid var(--border); border-radius:12px; padding:10px; transition:border-color .15s; }
    .lux-item.sel { border-color:var(--gold); background:var(--gold-soft); }
    .pill-ok { background:var(--green-soft); color:var(--green); padding:2px 7px; border-radius:99px; font-size:10px; font-weight:700; }
    .pill-warn { background:var(--gold-soft); color:var(--gold); border:1px solid var(--gold-border); padding:2px 7px; border-radius:99px; font-size:10px; font-weight:700; }
    .pill-err { background:rgba(220,38,38,.14); color:var(--danger); padding:2px 7px; border-radius:99px; font-size:10px; font-weight:700; }
    .mob-nav { display:none; }
    @media (max-width:768px) {
      #appTabSeg { display:none; }
      .mob-nav { position:fixed; bottom:0; left:0; right:0; z-index:30; display:grid; grid-template-columns:repeat(3,1fr); background:var(--header); border-top:1px solid var(--border); padding:6px 10px calc(6px + env(safe-area-inset-bottom)); gap:6px; }
      .mob-nav button { background:transparent; border:1px solid transparent; border-radius:12px; padding:7px 4px; font-size:11px; font-weight:700; color:var(--muted); display:flex; flex-direction:column; align-items:center; gap:2px; cursor:pointer; }
      .mob-nav button.active { background:var(--gold-soft); border-color:var(--gold-border); color:var(--gold); }
    }
  </style>
<script src="/cctv-shared.js"></script>
</head>
<body>
  <!-- Unified Duotone Champagne Gold SVG Sprite (matching Desktop FluentIcons) -->
  <svg xmlns="http://www.w3.org/2000/svg" style="display:none">
    <symbol id="ic-live" viewBox="0 0 24 24" fill="none">
      <rect x="2.5" y="6.5" width="13" height="11" rx="2.2" stroke="var(--icon-ink)" stroke-width="1.8"/>
      <path d="M15.5 9.8l5-2.6a.7.7 0 0 1 1 .6v8.4a.7.7 0 0 1-1 .6l-5-2.6" stroke="var(--icon-gold)" stroke-width="1.8" stroke-linejoin="round"/>
      <circle cx="7" cy="10.5" r="1.1" fill="var(--icon-gold)"/>
    </symbol>
    <symbol id="ic-tools" viewBox="0 0 24 24" fill="none">
      <path d="M17.2 5.8a3.8 3.8 0 0 0-4.8 4.8l-6.2 6.2a1.6 1.6 0 1 0 2.2 2.2l6.2-6.2a3.8 3.8 0 0 0 4.8-4.8l-2.2 2.2-2-2 2-2.4z" stroke="var(--icon-ink)" stroke-width="1.75" stroke-linejoin="round"/>
      <path d="M6.2 6.2l3 3m5.8 5.8l3.2 3.2" stroke="var(--icon-gold)" stroke-width="1.8" stroke-linecap="round"/>
    </symbol>
    <symbol id="ic-sadp" viewBox="0 0 24 24" fill="none">
      <circle cx="11" cy="11" r="6.5" stroke="var(--icon-ink)" stroke-width="1.8"/>
      <path d="M15.8 15.8L20 20" stroke="var(--icon-gold)" stroke-width="2" stroke-linecap="round"/>
      <path d="M11 7.5l1.1 2.4 2.4 1.1-2.4 1.1-1.1 2.4-1.1-2.4-2.4-1.1 2.4-1.1 1.1-2.4z" stroke="var(--icon-gold)" stroke-width="1.5" stroke-linejoin="round"/>
    </symbol>
    <symbol id="ic-nvr" viewBox="0 0 24 24" fill="none">
      <rect x="3.5" y="12.5" width="17" height="6.8" rx="2" stroke="var(--icon-ink)" stroke-width="1.8"/>
      <circle cx="7.5" cy="15.9" r="1.1" fill="var(--icon-gold)"/>
      <path d="M11 15.9h6" stroke="var(--icon-gold)" stroke-width="1.8" stroke-linecap="round"/>
      <path d="M8.5 9.2a5.2 5.2 0 0 1 7 0M6.2 6.8a8.5 8.5 0 0 1 11.6 0" stroke="var(--icon-gold)" stroke-width="1.7" stroke-linecap="round"/>
    </symbol>
    <symbol id="ic-poe" viewBox="0 0 24 24" fill="none">
      <rect x="3.5" y="5" width="17" height="14" rx="2.2" stroke="var(--icon-ink)" stroke-width="1.8"/>
      <path d="M7 9h10v4.8h-2.2v2.2H9.2v-2.2H7V9z" stroke="var(--icon-gold)" stroke-width="1.6" stroke-linejoin="round"/>
      <path d="M9.8 9v2M12 9v2M14.2 9v2" stroke="var(--icon-ink)" stroke-width="1.5" stroke-linecap="round"/>
    </symbol>
    <symbol id="ic-calc" viewBox="0 0 24 24" fill="none">
      <path d="M4.5 5.5v13a1.5 1.5 0 0 0 1.5 1.5h13.5" stroke="var(--icon-ink)" stroke-width="1.8" stroke-linecap="round"/>
      <path d="M8.5 16.5v-4.5M12.5 16.5V8M16.5 16.5v-6.5M20 16.5v-3" stroke="var(--icon-gold)" stroke-width="2" stroke-linecap="round"/>
    </symbol>
    <symbol id="ic-home" viewBox="0 0 24 24" fill="none">
      <path d="M4 11l8-6.5L20 11v8.5a1.5 1.5 0 0 1-1.5 1.5h-13A1.5 1.5 0 0 1 4 19.5V11z" stroke="var(--icon-ink)" stroke-width="1.8" stroke-linejoin="round"/>
      <path d="M9.5 21v-6h5v6" stroke="var(--icon-gold)" stroke-width="1.8" stroke-linejoin="round"/>
    </symbol>
    <symbol id="ic-snap" viewBox="0 0 24 24" fill="none">
      <path d="M4 8.5h3.2l1.6-2.5h6.4l1.6 2.5H20a1.5 1.5 0 0 1 1.5 1.5v8.5A1.5 1.5 0 0 1 20 20H4a1.5 1.5 0 0 1-1.5-1.5V10A1.5 1.5 0 0 1 4 8.5z" stroke="var(--icon-ink)" stroke-width="1.8" stroke-linejoin="round"/>
      <circle cx="12" cy="14" r="3.2" stroke="var(--icon-gold)" stroke-width="1.8"/>
    </symbol>
    <symbol id="ic-lock" viewBox="0 0 24 24" fill="none">
      <path d="M8 10.5V8a4 4 0 0 1 8 0v2.5" stroke="var(--icon-ink)" stroke-width="1.8" stroke-linecap="round"/>
      <rect x="5.5" y="10.5" width="13" height="9.5" rx="2.2" stroke="var(--icon-ink)" stroke-width="1.8"/>
      <circle cx="12" cy="14.8" r="1.2" fill="var(--icon-gold)"/>
      <path d="M12 16v1.8" stroke="var(--icon-gold)" stroke-width="1.8" stroke-linecap="round"/>
    </symbol>
    <symbol id="ic-layers" viewBox="0 0 24 24" fill="none">
      <path d="M12 4L3.5 8.5 12 13l8.5-4.5L12 4z" stroke="var(--icon-ink)" stroke-width="1.8" stroke-linejoin="round"/>
      <path d="M3.5 12.5L12 17l8.5-4.5M3.5 16.5L12 21l8.5-4.5" stroke="var(--icon-gold)" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/>
    </symbol>
    <symbol id="ic-refresh" viewBox="0 0 24 24" fill="none">
      <path d="M19.5 12a7.5 7.5 0 1 1-2.2-5.3L19.5 9" stroke="var(--icon-ink)" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/>
      <path d="M19.5 4.5V9H15" stroke="var(--icon-gold)" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/>
    </symbol>
    <symbol id="ic-sun" viewBox="0 0 24 24" fill="none">
      <circle cx="12" cy="12" r="4" stroke="var(--icon-gold)" stroke-width="1.9"/>
      <path d="M12 3v2M12 19v2M3 12h2M19 12h2M5.6 5.6l1.4 1.4M17 17l1.4 1.4M18.4 5.6L17 7M7 17l-1.4 1.4" stroke="var(--icon-gold)" stroke-width="1.8" stroke-linecap="round"/>
    </symbol>
    <symbol id="ic-moon" viewBox="0 0 24 24" fill="none">
      <path d="M19 14.5A7.5 7.5 0 0 1 9.5 5a7.5 7.5 0 1 0 9.5 9.5z" stroke="var(--icon-gold)" stroke-width="1.9" stroke-linejoin="round"/>
    </symbol>
    <symbol id="ic-auto" viewBox="0 0 24 24" fill="none">
      <rect x="3.5" y="5" width="17" height="11.5" rx="2" stroke="var(--icon-ink)" stroke-width="1.8"/>
      <path d="M12 16.5V20M8.5 20h7" stroke="var(--icon-gold)" stroke-width="1.8" stroke-linecap="round"/>
    </symbol>
  </svg>
  <header>
    <div class="brand">
      <img src="/icon-light.png" alt="CCTV Manager" class="logo-light" style="width:32px;height:32px;object-fit:contain;flex-shrink:0" />
      <img src="/icon-dark.png" alt="CCTV Manager" class="logo-dark" style="width:32px;height:32px;object-fit:contain;flex-shrink:0" />
      <div>
        <div>CCTV Manager</div>
        <div style="font-size:10px;color:var(--gold);font-weight:600">iOS / Android PWA · KTV</div>
      </div>
    </div>
    <div class="controls">
      <div class="seg" id="appTabSeg">
        <button data-tab="live" class="active">Giám sát</button>
        <button data-tab="field">KTV Thi công</button>
        <button data-tab="sadp">SADP Tools</button>
      </div>
      <div class="seg" id="layoutSeg">
        <button data-l="1">1</button>
        <button data-l="4" class="active">4</button>
        <button data-l="9">9</button>
      </div>
      <div class="seg" id="qualSeg">
        <button data-q="sd" class="active-sd">SD</button>
        <button data-q="hd">HD</button>
      </div>
      <select id="modeSel" class="btn">
        <option value="webrtc">Auto (WebRTC)</option>
        <option value="mjpeg">JPEG</option>
        <option value="mp4">MP4</option>
      </select>
      <button class="btn btn-ico" id="themeBtn" onclick="cycleTheme()" title="Chuyển Sáng / Tối / Tự động"><svg class="ico"><use href="#ic-auto"/></svg></button>
      <button class="btn btn-ico" onclick="loadInfo()" title="Làm mới"><svg class="ico"><use href="#ic-refresh"/></svg></button>
    </div>
  </header>

  <main id="liveMain">
    <section id="grid" class="grid-wrap grid-4"></section>

    <aside class="panel">
      <h3>
        <span>Điều khiển PTZ</span>
        <span id="selCamLabel" style="font-size:11px;color:var(--gold);font-weight:700">Chưa chọn cam</span>
      </h3>
      <div class="ptz-pad">
        <button data-p="-1" data-t="1">↖</button>
        <button data-p="0" data-t="1">↑</button>
        <button data-p="1" data-t="1">↗</button>
        <button data-p="-1" data-t="0">←</button>
        <button class="stop" onclick="ptzCmd('stop')">■</button>
        <button data-p="1" data-t="0">→</button>
        <button data-p="-1" data-t="-1">↙</button>
        <button data-p="0" data-t="-1">↓</button>
        <button data-p="1" data-t="-1">↘</button>
      </div>
      <div style="display:flex;gap:6px;justify-content:center">
        <button class="btn btn-ico" onclick="ptzCmd('home')"><svg class="ico"><use href="#ic-home"/></svg>Home</button>
        <button class="btn btn-ico" onclick="takeSnap()"><svg class="ico"><use href="#ic-snap"/></svg>Chụp ảnh</button>
      </div>
      <div>
        <div style="font-size:11px;color:var(--muted);margin-bottom:6px">Preset nhanh</div>
        <div class="presets">
          <button class="btn" onclick="ptzCmd('goto_preset',0,0,'1')">P1</button>
          <button class="btn" onclick="ptzCmd('goto_preset',0,0,'2')">P2</button>
          <button class="btn" onclick="ptzCmd('goto_preset',0,0,'3')">P3</button>
          <button class="btn" onclick="ptzCmd('goto_preset',0,0,'4')">P4</button>
        </div>
      </div>
      <div>
        <div style="font-size:11px;color:var(--muted);margin-bottom:6px">Danh sách Camera (<span id="camCount">0</span>)</div>
        <div id="camList" class="cam-list"></div>
      </div>
    </aside>
  </main>

  <section id="fieldMain" class="field-wrap">
    <div class="field-grid">
      <div class="fcard">
        <h3><span class="h3t"><svg class="ico"><use href="#ic-sadp"/></svg>Quét Cổng CCTV &amp; Đo Ping (Trên mạng LAN PC)</span></h3>
        <div class="frow">
          <input id="ftIp" class="finp" placeholder="VD: 192.168.1.64" />
          <button class="btn primary" onclick="ftScanPorts()">Quét 11 cổng</button>
          <button class="btn" onclick="ftPing()">Đo Ping</button>
        </div>
        <div id="ftNetOut" class="mono">Nhập IP camera / đầu thu / Switch để kiểm tra kết nối trực tiếp...</div>
      </div>

      <div class="fcard">
        <h3><span class="h3t"><svg class="ico"><use href="#ic-calc"/></svg>Tính nhanh Ổ cứng &amp; Sụt áp cáp 12V</span></h3>
        <div class="frow">
          <input id="ftCams" type="number" class="finp" value="8" placeholder="Số cam" />
          <select id="ftRes" class="finp">
            <option value="2">2MP H.265</option>
            <option value="3" selected>4MP H.265</option>
            <option value="5.5">8MP H.265</option>
          </select>
          <input id="ftDays" type="number" class="finp" value="30" placeholder="Ngày" />
          <button class="btn primary" onclick="ftCalcQuick()">Tính</button>
        </div>
        <div class="frow">
          <input id="ftLen" type="number" class="finp" value="40" placeholder="Dài dây (m)" />
          <select id="ftWire" class="finp">
            <option value="0.188">Cat5e Đồng</option>
            <option value="0.31">Cat5e Nhôm CCA</option>
            <option value="0.072">Dây đôi 2x0.5</option>
          </select>
          <input id="ftWatt" type="number" class="finp" value="10" placeholder="Watt" />
        </div>
        <div id="ftCalcOut" class="mono">Nhấn Tính để xem dung lượng ổ cứng &amp; điện áp cuối dây 12V.</div>
      </div>
    </div>

    <div class="fcard">
      <h3><span class="h3t"><svg class="ico"><use href="#ic-nvr"/></svg>Đầu thu NVR/DVR (Quản lý không cần IE)</span><button class="btn btn-ico" style="padding:4px 9px" onclick="loadFieldInfra()"><svg class="ico"><use href="#ic-refresh"/></svg>Tải lại</button></h3>
      <div class="lux-item" style="margin-bottom:10px">
        <div style="font-weight:700;color:var(--gold);margin-bottom:6px">+ Thêm Camera Thủ Công (Đa Hãng)</div>
        <div class="frow">
          <input id="camAddIp" placeholder="IP camera (VD: 192.168.1.64)" style="flex:1;min-width:130px" />
          <select id="camAddBrand" style="max-width:130px">
            <option>Hikvision</option><option>Dahua</option><option>KBVision</option><option>IMOU</option>
            <option>EZVIZ</option><option>XMeye</option><option>Tapo</option><option>Uniview</option><option>Hi3510</option>
          </select>
          <input id="camAddUser" value="admin" placeholder="User" style="max-width:95px" />
          <input id="camAddPass" type="password" placeholder="Mật khẩu" style="max-width:120px" />
          <input id="camAddPort" type="number" value="554" placeholder="Port" style="max-width:74px" />
          <input id="camAddCh" type="number" value="1" placeholder="CH" style="max-width:56px" />
          <button class="btn primary" onclick="camAddManual()">+ Lưu</button>
        </div>
      </div>
      <div id="ftNvrList" style="display:flex;flex-direction:column;gap:8px;font-size:12px">Đang tải...</div>
      <pre id="ftInfraOut" style="display:none;background:var(--item);border:1px solid var(--border);border-radius:10px;padding:10px;font-size:11px;white-space:pre-wrap;margin-top:8px;max-height:220px;overflow:auto"></pre>
    </div>

    <div class="fcard">
      <h3><span class="h3t"><svg class="ico"><use href="#ic-poe"/></svg>Switch PoE &amp; Reset nguồn từng cổng (Chạm vào cổng để Reset PoE)</span></h3>
      <div id="ftSwList" style="display:flex;flex-direction:column;gap:10px;font-size:12px">Đang tải...</div>
    </div>
  </section>

  <section id="sadpMain" class="field-wrap">
    <div class="fcard">
      <h3><span class="h3t"><svg class="ico"><use href="#ic-sadp"/></svg>SADP Tools / ConfigTool Đa Hãng (Hikvision · Dahua · IMOU · ONVIF)</span></h3>
      <div class="frow">
        <button class="btn primary btn-ico" id="sadpScanBtn" onclick="sadpScan()"><svg class="ico"><use href="#ic-refresh"/></svg>Quét thiết bị LAN</button>
        <input id="sadpFilter" class="finp" placeholder="Lọc IP, MAC, Serial, Model..." oninput="renderSadpList()" />
        <button class="btn sd btn-ico" id="sadpBatchBtn" style="display:none" onclick="openSadpBatch()"><svg class="ico"><use href="#ic-layers"/></svg>Đổi IP hàng loạt</button>
      </div>
      <div id="sadpList" style="display:flex;flex-direction:column;gap:8px;font-size:12px">Bấm "Quét thiết bị LAN" để dò xuyên lớp mạng (UDP 37020 / 37810 / 3702).</div>
    </div>

    <div class="fcard" id="sadpDetailCard" style="display:none">
      <h3 id="sadpDetailTitle">Cấu hình thiết bị</h3>
      <div id="sadpDetailMeta" class="mono"></div>
      <div class="frow">
        <input id="sdNewIp" class="finp" placeholder="IPv4 mới" />
        <input id="sdMask" class="finp" value="255.255.255.0" placeholder="Subnet Mask" />
      </div>
      <div class="frow">
        <input id="sdGw" class="finp" placeholder="Gateway" />
        <input id="sdPort" type="number" class="finp" value="80" placeholder="HTTP Port" />
        <label style="font-size:12px;display:flex;align-items:center;gap:4px"><input id="sdDhcp" type="checkbox" /> DHCP</label>
      </div>
      <div class="frow">
        <input id="sdUser" class="finp" value="admin" placeholder="User" />
        <input id="sdPass" type="password" class="finp" placeholder="Mật khẩu thiết bị" />
      </div>
      <div class="frow">
        <button class="btn primary" onclick="sadpModify()">Áp dụng Đổi IP</button>
        <button class="btn sd" onclick="sadpAddToApp()">+ Thêm vào App</button>
        <button class="btn" id="sdResetBtn" onclick="sadpResetXml()">Tải XML Reset MK</button>
      </div>
      <div id="sdActBox" style="border-top:1px solid var(--border);padding-top:10px;display:flex;flex-direction:column;gap:8px">
        <div style="font-size:11.5px;color:var(--gold);font-weight:700">Kích hoạt thiết bị Hikvision mới (Inactive → Active)</div>
        <div class="frow">
          <input id="sdActPass" type="password" class="finp" placeholder="Mật khẩu kích hoạt mới (8-16 ký tự)" />
          <button class="btn sd" onclick="sadpActivate()">Kích hoạt</button>
        </div>
      </div>
    </div>

    <div class="fcard" id="sadpBatchCard" style="display:none">
      <h3><span class="h3t"><svg class="ico"><use href="#ic-layers"/></svg>Đổi IP hàng loạt tự tăng dần (<span id="sdBatchCount">0</span> thiết bị)</span></h3>
      <div class="frow">
        <input id="sbStartIp" class="finp" value="192.168.1.101" placeholder="IP bắt đầu" />
        <input id="sbMask" class="finp" value="255.255.255.0" placeholder="Subnet" />
        <input id="sbGw" class="finp" value="192.168.1.1" placeholder="Gateway" />
      </div>
      <div class="frow">
        <input id="sbUser" class="finp" value="admin" placeholder="Tài khoản chung" />
        <input id="sbPass" type="password" class="finp" placeholder="Mật khẩu chung" />
        <button class="btn primary" onclick="sadpRunBatch()">Thực hiện</button>
        <button class="btn" onclick="document.getElementById('sadpBatchCard').style.display='none'">Đóng</button>
      </div>
      <div id="sbResult" class="mono"></div>
    </div>
  </section>

  <nav class="mob-nav" id="mobNav">
    <button data-tab="live" class="active"><svg class="ico-lg"><use href="#ic-live"/></svg><span>Giám sát</span></button>
    <button data-tab="field"><svg class="ico-lg"><use href="#ic-tools"/></svg><span>KTV Thi công</span></button>
    <button data-tab="sadp"><svg class="ico-lg"><use href="#ic-sadp"/></svg><span>SADP Tools</span></button>
  </nav>

  <div id="pinModal" class="pin-overlay">
    <div class="pin-box">
      <div style="font-weight:700;font-size:15px;display:flex;align-items:center;gap:8px"><svg class="ico-lg"><use href="#ic-lock"/></svg>Nhập mã PIN Web App</div>
      <div style="font-size:12px;color:var(--muted)">Hệ thống đang bật bảo vệ truy cập qua mạng LAN/VPN.</div>
      <input id="pinInput" type="password" placeholder="Nhập mã PIN..." />
      <button class="btn primary" style="padding:10px" onclick="submitPin()">Mở khóa</button>
    </div>
  </div>
  <div id="toast" class="toast"></div>

<script>
let SESSION_TOKEN = sessionStorage.getItem('cctv_session_token') || '';
let SESSION_ROLE = sessionStorage.getItem('cctv_session_role') || 'viewer';
let cameras = [];
let layout = 4;
let quality = 'sd';
let mode = 'webrtc';
let selectedCamId = null;
let cleanups = [];

function notify(msg) {
  const t = document.getElementById('toast');
  t.textContent = msg; t.style.display = 'block';
  clearTimeout(window._tt);
  window._tt = setTimeout(() => t.style.display = 'none', 2600);
}
function pinQs() { return ''; }
function headers() { return SESSION_TOKEN ? { 'Authorization': 'Bearer ' + SESSION_TOKEN } : {}; }

async function submitPin() {
  const pinVal = document.getElementById('pinInput').value.trim();
  try {
    const lr = await fetch('/api/auth/login', {
      method: 'POST',
      credentials: 'same-origin',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ pin: pinVal })
    });
    const ld = await lr.json().catch(() => ({}));
    if (lr.status === 429) { notify(ld.message || 'Thử lại sau 60 giây'); return; }
    if (!lr.ok || !ld.ok) { notify(ld.message || 'Mã PIN không đúng'); return; }
    SESSION_TOKEN = ld.token || '';
    SESSION_ROLE = ld.role || 'viewer';
    sessionStorage.setItem('cctv_session_token', SESSION_TOKEN);
    sessionStorage.setItem('cctv_session_role', SESSION_ROLE);
    localStorage.removeItem('cctv_web_pin');
    document.getElementById('pinModal').style.display = 'none';
    notify('Đã đăng nhập (' + SESSION_ROLE.toUpperCase() + ')');
    loadInfo();
  } catch (e) {
    notify('Lỗi đăng nhập: ' + e.message);
  }
}

async function loadInfo() {
  try {
    const r = await fetch('/api/info', { credentials: 'same-origin', headers: headers() });
    if (r.status === 401) {
      document.getElementById('pinModal').style.display = 'flex';
      return;
    }
    const data = await r.json();
    cameras = data.cameras || [];
    document.getElementById('camCount').textContent = cameras.length;
    if (!selectedCamId && cameras.length > 0) selectedCamId = cameras[0].id;
    renderCamList();
    renderGrid();
  } catch (e) {
    notify('Không thể kết nối máy chủ CCTV');
  }
}

function renderCamList() {
  const el = document.getElementById('camList');
  el.innerHTML = '';
  cameras.forEach(c => {
    const div = document.createElement('div');
    div.className = 'cam-item' + (c.id === selectedCamId ? ' active' : '');
    div.innerHTML = `<span><b>${escH(c.name)}</b><br><span style="font-size:10px;color:#94a3b8">${escH(c.brand)} · ${escH(c.ip)}</span></span><span class="dot" style="background:${c.status==='online'?'#10b981':'#64748b'}"></span>`;
    div.onclick = () => {
      selectedCamId = c.id;
      document.getElementById('selCamLabel').textContent = c.name;
      renderCamList();
      if (layout === 1) renderGrid();
      else highlightSelected();
    };
    el.appendChild(div);
  });
  const sel = cameras.find(c => c.id === selectedCamId);
  document.getElementById('selCamLabel').textContent = sel ? sel.name : 'Chưa chọn cam';
}

function highlightSelected() {
  document.querySelectorAll('.cell').forEach(el => {
    el.classList.toggle('selected', el.dataset.id === selectedCamId);
  });
}

function clearStreams() {
  cleanups.forEach(fn => { try { fn(); } catch {} });
  cleanups = [];
}

function renderGrid() {
  clearStreams();
  const grid = document.getElementById('grid');
  grid.className = 'grid-wrap grid-' + layout;
  grid.innerHTML = '';
  let list = layout === 1 && selectedCamId
    ? cameras.filter(c => c.id === selectedCamId)
    : cameras.slice(0, layout);
  if (list.length === 0) {
    grid.innerHTML = '<div style="padding:40px;text-align:center;color:#94a3b8;grid-column:1/-1">Chưa có camera nào trong hệ thống. Hãy thêm camera trên ứng dụng máy tính.</div>';
    return;
  }
  list.forEach(cam => {
    const cell = document.createElement('div');
    cell.className = 'cell' + (cam.id === selectedCamId ? ' selected' : '');
    cell.dataset.id = cam.id;
    cell.onclick = () => {
      selectedCamId = cam.id;
      renderCamList();
      highlightSelected();
    };
    cell.ondblclick = () => {
      selectedCamId = cam.id;
      layout = layout === 1 ? 4 : 1;
      syncLayoutButtons();
      renderGrid();
    };
    cell.innerHTML = `
      <div class="osd"><span class="dot"></span><span>${cam.name}</span><span class="tag ${quality==='hd'?'hd':''}">${quality.toUpperCase()}</span></div>
      <div class="cell-tools">
        <button onclick="event.stopPropagation();selectedCamId='${cam.id}';takeSnap()">📷</button>
      </div>`;
    grid.appendChild(cell);
    mountStream(cell, cam);
  });
}

function mountStream(cell, cam) {
  if (mode === 'mjpeg') {
    const img = document.createElement('img');
    cell.appendChild(img);
    let stop = false, blobUrl = null;
    const ctrl = new AbortController();
    (async () => {
      while (!stop) {
        try {
          const r = await fetch(`/api/frame.jpeg?id=${encodeURIComponent(cam.id)}&q=${quality}${pinQs()}&t=${Date.now()}`, { signal: ctrl.signal });
          if (r.ok) {
            const b = await r.blob();
            if (!stop && b.size > 100) {
              const u = URL.createObjectURL(b);
              if (blobUrl) URL.revokeObjectURL(blobUrl);
              blobUrl = u;
              img.src = u;
            }
          }
        } catch {}
        await new Promise(r => setTimeout(r, 220));
      }
    })();
    cleanups.push(() => { stop = true; ctrl.abort(); if (blobUrl) URL.revokeObjectURL(blobUrl); });
    return;
  }

  const video = document.createElement('video');
  video.autoplay = true; video.muted = true; video.playsInline = true;
  cell.appendChild(video);

  if (mode === 'mp4') {
    video.src = `/api/stream.mp4?id=${encodeURIComponent(cam.id)}&q=${quality}${pinQs()}&t=${Date.now()}`;
    video.play().catch(() => {});
    cleanups.push(() => { video.pause(); video.removeAttribute('src'); video.load(); });
    return;
  }

  let pc = new RTCPeerConnection({ iceServers: [] });
  const ctrl = new AbortController();
  pc.addTransceiver('video', { direction: 'recvonly' });
  pc.addTransceiver('audio', { direction: 'recvonly' });
  pc.ontrack = ev => { if (ev.streams[0]) video.srcObject = ev.streams[0]; };
  (async () => {
    try {
      const offer = await pc.createOffer();
      await pc.setLocalDescription(offer);
      const timer = setTimeout(() => ctrl.abort(), 9000);
      const r = await fetch(`/api/webrtc?id=${encodeURIComponent(cam.id)}&q=${quality}${pinQs()}`, {
        method: 'POST', headers: { 'Content-Type': 'application/sdp', ...headers() }, body: offer.sdp, signal: ctrl.signal
      });
      clearTimeout(timer);
      if (!r.ok) throw new Error('WebRTC fail');
      const sdp = await r.text();
      await pc.setRemoteDescription({ type: 'answer', sdp });
    } catch {
      try { pc.close(); } catch {}
      video.srcObject = null;
      video.src = `/api/stream.mp4?id=${encodeURIComponent(cam.id)}&q=${quality}${pinQs()}&t=${Date.now()}`;
      video.play().catch(() => {});
    }
  })();
  cleanups.push(() => { ctrl.abort(); try { pc.close(); } catch {} video.pause(); video.srcObject = null; });
}

async function ptzCmd(action, pan=0, tilt=0, preset=null) {
  if (!selectedCamId) return notify('Hãy chọn camera trước');
  try {
    const r = await fetch('/api/ptz', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', ...headers() },
      body: JSON.stringify({ camera_id: selectedCamId, action, pan, tilt, zoom: 0, speed: 0.6, preset })
    });
    const d = await r.json();
    if (!d.ok) notify(d.error || 'Lỗi PTZ');
    else if (action !== 'move' && action !== 'stop') notify(d.message || 'PTZ OK');
  } catch { notify('Lỗi gửi lệnh PTZ'); }
}

function takeSnap() {
  if (!selectedCamId) return;
  const a = document.createElement('a');
  a.href = `/api/frame.jpeg?id=${encodeURIComponent(selectedCamId)}&q=${quality}${pinQs()}&t=${Date.now()}`;
  a.download = `cctv_${selectedCamId}_${Date.now()}.jpg`;
  a.click();
}

function syncLayoutButtons() {
  document.querySelectorAll('#layoutSeg button').forEach(b => b.classList.toggle('active', Number(b.dataset.l) === layout));
}

document.querySelectorAll('#layoutSeg button').forEach(b => b.onclick = () => {
  layout = Number(b.dataset.l); syncLayoutButtons(); renderGrid();
});
document.querySelectorAll('#qualSeg button').forEach(b => b.onclick = () => {
  quality = b.dataset.q;
  document.querySelectorAll('#qualSeg button').forEach(x => {
    x.classList.remove('active', 'active-sd');
    if (x.dataset.q === quality) x.classList.add(quality === 'sd' ? 'active-sd' : 'active');
  });
  notify('Đã chuyển luồng ' + quality.toUpperCase());
  renderGrid();
});
document.getElementById('modeSel').onchange = e => { mode = e.target.value; renderGrid(); };

let ptzAt = 0, ptzDown = false;
document.querySelectorAll('.ptz-pad button[data-p]').forEach(btn => {
  const start = () => { ptzDown = true; ptzAt = Date.now(); ptzCmd('move', Number(btn.dataset.p), Number(btn.dataset.t)); };
  const stop = () => {
    if (!ptzDown) return;
    ptzDown = false;
    const wait = Math.max(0, 260 - (Date.now() - ptzAt));
    setTimeout(() => ptzCmd('stop'), wait);
  };
  btn.addEventListener('pointerdown', start);
  btn.addEventListener('pointerup', stop);
  btn.addEventListener('pointerleave', stop);
  btn.addEventListener('pointercancel', stop);
});

function switchMainTab(t) {
  document.querySelectorAll('#appTabSeg button, #mobNav button').forEach(x => x.classList.toggle('active', x.dataset.tab === t));
  document.getElementById('liveMain').style.display = t === 'live' ? 'grid' : 'none';
  document.getElementById('fieldMain').style.display = t === 'field' ? 'flex' : 'none';
  document.getElementById('sadpMain').style.display = t === 'sadp' ? 'flex' : 'none';
  if (t === 'field') { loadFieldInfra(); ftCalcQuick(); }
  if (t === 'sadp' && !sadpDevices.length) { sadpScan(); }
}
document.querySelectorAll('#appTabSeg button, #mobNav button').forEach(b => b.onclick = () => switchMainTab(b.dataset.tab));

function applyTheme(mode) {
  localStorage.setItem('cctv_pwa_theme', mode);
  const dark = mode === 'dark' || (mode === 'auto' && window.matchMedia('(prefers-color-scheme: dark)').matches);
  document.documentElement.classList.toggle('dark', dark);
  const btn = document.getElementById('themeBtn');
  if (btn) btn.innerHTML = `<svg class="ico"><use href="#${mode === 'auto' ? 'ic-auto' : dark ? 'ic-moon' : 'ic-sun'}"/></svg>`;
}
function cycleTheme() {
  const cur = localStorage.getItem('cctv_pwa_theme') || 'auto';
  const next = cur === 'auto' ? 'light' : cur === 'light' ? 'dark' : 'auto';
  applyTheme(next);
  notify('Giao diện: ' + (next === 'auto' ? 'Tự động' : next === 'light' ? 'Sáng Warm Ivory' : 'Tối Obsidian Gold'));
}
applyTheme(localStorage.getItem('cctv_pwa_theme') || 'auto');

let sadpDevices = [];
let sadpSelected = null;
let sadpChecked = new Set();

async function sadpScan() {
  const btn = document.getElementById('sadpScanBtn');
  btn.textContent = 'Đang quét...';
  try {
    const r = await fetch('/api/field/sadp-scan', { headers: headers() });
    if (r.status === 401) { document.getElementById('pinModal').style.display = 'flex'; return; }
    const d = await r.json();
    if (!d.ok) { notify(d.error || 'Lỗi quét SADP'); return; }
    sadpDevices = d.devices || [];
    notify(`Tìm thấy ${sadpDevices.length} thiết bị SADP/DHIP/ONVIF`);
    renderSadpList();
  } catch { notify('Không kết nối được dịch vụ quét SADP'); }
  finally { btn.innerHTML = '<svg class="ico"><use href="#ic-refresh"/></svg>Quét thiết bị LAN'; }
}

function renderSadpList() {
  const q = (document.getElementById('sadpFilter').value || '').trim().toLowerCase();
  const list = sadpDevices.filter(d => !q || (d.ip + d.mac + d.serial + d.model + d.brand + d.protocol).toLowerCase().includes(q));
  const el = document.getElementById('sadpList');
  const bBtn = document.getElementById('sadpBatchBtn');
  bBtn.style.display = sadpChecked.size >= 2 ? 'inline-block' : 'none';
  bBtn.textContent = `Đổi IP hàng loạt (${sadpChecked.size})`;
  if (!list.length) {
    el.innerHTML = '<div style="color:#94a3b8">Không tìm thấy thiết bị nào trên mạng LAN.</div>';
    return;
  }
  el.innerHTML = list.map(d => {
    const isSel = sadpSelected && sadpSelected.id === d.id;
    const isChk = sadpChecked.has(d.id);
    const stBadge = d.activated
      ? '<span class="pill-ok">Active</span>'
      : '<span class="pill-warn">Inactive</span>';
    const subBadge = !d.same_subnet
      ? ' <span class="pill-err">Khác lớp mạng</span>'
      : '';
    return `<div onclick="sadpPick('${escH(String(d.id || '').replace(/'/g,''))}')" class="lux-item ${isSel ? 'sel' : ''}" style="display:flex;gap:8px;align-items:flex-start;cursor:pointer">
      <input type="checkbox" ${isChk ? 'checked' : ''} onclick="event.stopPropagation();sadpToggleChk('${escH(String(d.id || '').replace(/'/g,''))}')" style="margin-top:3px" />
      <div style="flex:1;min-width:0">
        <div style="display:flex;justify-content:space-between;gap:6px;flex-wrap:wrap">
          <b>${escH(d.brand)} · ${escH(d.model)} <span style="color:var(--gold)">[${escH(d.protocol)}]</span></b>
          <div>${stBadge}${subBadge}</div>
        </div>
        <div class="mono" style="margin-top:3px">IP: ${escH(d.ip)}:${escH(d.http_port)} (${d.dhcp ? 'DHCP' : 'Tĩnh'}) · MAC: ${escH(d.mac || '-')}</div>
        <div style="font-size:10.5px;color:var(--muted)">SN: ${escH(d.serial || '-')} · FW: ${escH(d.firmware || '-')}</div>
      </div>
    </div>`;
  }).join('');
}

function sadpToggleChk(id) {
  if (sadpChecked.has(id)) sadpChecked.delete(id); else sadpChecked.add(id);
  renderSadpList();
}

function sadpPick(id) {
  const d = sadpDevices.find(x => x.id === id);
  if (!d) return;
  sadpSelected = d;
  document.getElementById('sadpDetailCard').style.display = 'flex';
  document.getElementById('sadpDetailTitle').textContent = `Cấu hình: ${d.brand} ${d.model} (${d.protocol})`;
  document.getElementById('sadpDetailMeta').textContent = `MAC: ${d.mac || '-'} · SN: ${d.serial || '-'} · FW: ${d.firmware || '-'}`;
  document.getElementById('sdNewIp').value = d.ip;
  document.getElementById('sdMask').value = d.subnet_mask || '255.255.255.0';
  document.getElementById('sdGw').value = d.gateway || (d.ip.includes('.') ? d.ip.split('.').slice(0,3).join('.') + '.1' : '');
  document.getElementById('sdPort').value = d.http_port || 80;
  document.getElementById('sdDhcp').checked = !!d.dhcp;
  document.getElementById('sdResetBtn').style.display = d.protocol === 'SADP' ? 'inline-block' : 'none';
  renderSadpList();
}

async function sadpModify() {
  if (!sadpSelected) return;
  const pass = document.getElementById('sdPass').value;
  if (!pass) return notify('Nhập mật khẩu quản trị thiết bị trước');
  notify('Đang gửi lệnh đổi IP...');
  try {
    const r = await fetch('/api/field/sadp-modify', {
      method:'POST', headers:{'Content-Type':'application/json',...headers()},
      body: JSON.stringify({
        protocol: sadpSelected.protocol, brand: sadpSelected.brand,
        current_ip: sadpSelected.ip, mac: sadpSelected.mac,
        new_ip: document.getElementById('sdNewIp').value.trim(),
        subnet_mask: document.getElementById('sdMask').value.trim(),
        gateway: document.getElementById('sdGw').value.trim(),
        http_port: Number(document.getElementById('sdPort').value) || 80,
        dhcp: document.getElementById('sdDhcp').checked,
        username: document.getElementById('sdUser').value.trim() || 'admin',
        password: pass
      })
    });
    const d = await r.json();
    notify(d.ok ? d.message : (d.error || 'Lỗi đổi IP'));
    if (d.ok) setTimeout(sadpScan, 1800);
  } catch { notify('Lỗi kết nối'); }
}

async function sadpActivate() {
  if (!sadpSelected) return;
  const np = document.getElementById('sdActPass').value.trim();
  if (np.length < 8) return notify('Mật khẩu kích hoạt phải từ 8-16 ký tự');
  notify('Đang kích hoạt thiết bị...');
  try {
    const r = await fetch('/api/field/sadp-activate', {
      method:'POST', headers:{'Content-Type':'application/json',...headers()},
      body: JSON.stringify({
        protocol: sadpSelected.protocol, ip: sadpSelected.ip, mac: sadpSelected.mac,
        http_port: sadpSelected.http_port || 80, new_password: np
      })
    });
    const d = await r.json();
    notify(d.ok ? d.message : (d.error || 'Không kích hoạt được'));
    if (d.ok) { document.getElementById('sdPass').value = np; setTimeout(sadpScan, 1500); }
  } catch { notify('Lỗi kích hoạt'); }
}

async function sadpResetXml() {
  if (!sadpSelected) return;
  notify('Đang trích xuất mã Reset XML...');
  try {
    const r = await fetch('/api/field/sadp-reset-xml', {
      method:'POST', headers:{'Content-Type':'application/json',...headers()},
      body: JSON.stringify({ mac: sadpSelected.mac, ip: sadpSelected.ip, serial: sadpSelected.serial })
    });
    const d = await r.json();
    if (!d.ok) return notify(d.error || 'Không lấy được XML Reset');
    const blob = new Blob([d.xml], { type: 'application/xml' });
    const a = document.createElement('a');
    a.href = URL.createObjectURL(blob);
    a.download = d.filename || 'ResetPassword.xml';
    a.click();
    notify('Đã tải file ' + a.download + ' về điện thoại!');
  } catch { notify('Lỗi xuất XML Reset'); }
}

async function sadpAddToApp() {
  if (!sadpSelected) return;
  try {
    const r = await fetch('/api/field/sadp-add-camera', {
      method:'POST', headers:{'Content-Type':'application/json',...headers()},
      body: JSON.stringify({
        ip: sadpSelected.ip, brand: sadpSelected.brand, model: sadpSelected.model,
        mac: sadpSelected.mac, serial: sadpSelected.serial,
        http_port: sadpSelected.http_port, rtsp_port: sadpSelected.rtsp_port,
        username: document.getElementById('sdUser').value.trim() || 'admin',
        password: document.getElementById('sdPass').value
      })
    });
    const d = await r.json();
    notify(d.ok ? d.message : (d.error || 'Lỗi thêm camera'));
    if (d.ok) { loadInfo(); sadpScan(); }
  } catch { notify('Lỗi thêm camera'); }
}

function openSadpBatch() {
  document.getElementById('sdBatchCount').textContent = String(sadpChecked.size);
  const first = sadpDevices.find(d => sadpChecked.has(d.id));
  if (first && first.ip.includes('.')) {
    const p = first.ip.split('.').slice(0,3).join('.');
    document.getElementById('sbStartIp').value = p + '.101';
    document.getElementById('sbGw').value = p + '.1';
  }
  document.getElementById('sbPass').value = document.getElementById('sdPass').value;
  document.getElementById('sbResult').textContent = '';
  document.getElementById('sadpBatchCard').style.display = 'flex';
}

async function sadpRunBatch() {
  const sel = sadpDevices.filter(d => sadpChecked.has(d.id));
  const pass = document.getElementById('sbPass').value;
  if (!pass) return notify('Nhập mật khẩu chung trước');
  document.getElementById('sbResult').textContent = 'Đang đổi IP cho ' + sel.length + ' thiết bị...';
  try {
    const r = await fetch('/api/field/sadp-batch', {
      method:'POST', headers:{'Content-Type':'application/json',...headers()},
      body: JSON.stringify({
        devices: sel.map(d => ({ protocol:d.protocol, brand:d.brand, current_ip:d.ip, mac:d.mac, http_port:d.http_port||80, model:d.model })),
        start_ip: document.getElementById('sbStartIp').value.trim(),
        subnet_mask: document.getElementById('sbMask').value.trim(),
        gateway: document.getElementById('sbGw').value.trim(),
        dhcp: false,
        username: document.getElementById('sbUser').value.trim() || 'admin',
        password: pass
      })
    });
    const d = await r.json();
    if (!d.ok) { document.getElementById('sbResult').textContent = 'Lỗi: ' + d.error; return; }
    document.getElementById('sbResult').textContent = (d.outcomes || []).map(o => `${o.ok ? '✓' : '✗'} ${o.old_ip} → ${o.new_ip}: ${o.message}`).join('\n');
    setTimeout(sadpScan, 2000);
  } catch { document.getElementById('sbResult').textContent = 'Lỗi kết nối.'; }
}

if ('serviceWorker' in navigator) { navigator.serviceWorker.register('/sw.js').catch(() => {}); }

function escH(s) {
  return String(s ?? '').replace(/[&<>"']/g, c => ({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));
}
function showInfraOut(txt) {
  const el = document.getElementById('ftInfraOut');
  el.style.display = 'block';
  el.textContent = txt;
}
async function camAddManual() {
  const ip = document.getElementById('camAddIp').value.trim();
  if (!ip) return notify('Nhập IP camera trước');
  const payload = {
    ip,
    brand: document.getElementById('camAddBrand').value,
    username: document.getElementById('camAddUser').value.trim() || 'admin',
    password: document.getElementById('camAddPass').value,
    port: Number(document.getElementById('camAddPort').value) || 554,
    channel: Number(document.getElementById('camAddCh').value) || 1,
  };
  try {
    const r = await fetch('/api/cameras/save', { method:'POST', headers:{'Content-Type':'application/json',...headers()}, body:JSON.stringify(payload) });
    const d = await r.json();
    notify(d.ok ? d.message : (d.error || 'Lỗi lưu camera'));
    if (d.ok) { document.getElementById('camAddIp').value = ''; loadInfo(); }
  } catch { notify('Lỗi kết nối máy chủ'); }
}

async function loadFieldInfra() {
  try {
    const r = await fetch('/api/field/infra', { headers: headers() });
    if (r.status === 401) { document.getElementById('pinModal').style.display = 'flex'; return; }
    const d = await r.json();
    if (!document.getElementById('ftIp').value && cameras.length) document.getElementById('ftIp').value = cameras[0].ip;
    const nvrEl = document.getElementById('ftNvrList');
    if (!d.nvrs || !d.nvrs.length) {
      nvrEl.innerHTML = '<div style="color:#94a3b8">Chưa có đầu thu NVR/DVR nào được lưu trên máy chủ.</div>';
    } else {
      nvrEl.innerHTML = d.nvrs.map(n => `
        <div class="lux-item" style="display:flex;flex-wrap:wrap;justify-content:space-between;gap:8px;align-items:center">
          <div><b>${escH(n.name)}</b> <span style="color:var(--gold)">[${escH(n.brand)}]</span><div style="font-size:11px;color:var(--muted)">${escH(n.host)}:${escH(n.http_port)} · ${escH(n.channel_count)} kênh · ${escH(n.status)}</div></div>
          <div class="frow">
            <button class="btn" onclick="ftNvrAct('${escH(n.id)}','check')">Kiểm tra</button>
            <button class="btn" onclick="ftNvrAct('${escH(n.id)}','sync_time')">Đồng bộ giờ</button>
            <button class="btn" onclick="ftNvrNtp('${escH(n.id)}')">Bật NTP</button>
            <button class="btn" onclick="ftNvrHdd('${escH(n.id)}')">HDD</button>
            <button class="btn" onclick="ftNvrBuzzer('${escH(n.id)}')">Tắt còi</button>
            <button class="btn" onclick="ftNvrLogs('${escH(n.id)}')">Log</button>
            <button class="btn" onclick="ftNvrEncode('${escH(n.id)}')">Encode</button>
            <button class="btn" onclick="ftNvrBackup('${escH(n.id)}')">Backup</button>
            <button class="btn" onclick="ftNvrCmosCheck('${escH(n.id)}')">CMOS</button>
            <button class="btn" onclick="ftLoadSnapshots()">Rollback</button>
            <button class="btn" onclick="ftNvrDdns('${escH(n.id)}')">DDNS</button>
            <button class="btn" onclick="ftNvrXvr('${escH(n.id)}')">XVR IP/Analog</button>
            <button class="btn" style="border-color:var(--danger);color:var(--danger)" onclick="ftNvrAct('${escH(n.id)}','reboot')">Reboot</button>
          </div>
        </div>`).join('');
    }
    const swEl = document.getElementById('ftSwList');
    if (!d.switches || !d.switches.length) {
      swEl.innerHTML = '<div style="color:var(--muted)">Chưa có Switch PoE nào được lưu trên máy chủ.</div>';
    } else {
      swEl.innerHTML = d.switches.map(sw => {
        const count = Math.min(Math.max(sw.total_ports || 8, 4), 48);
        let btns = '';
        for (let p = 1; p <= count; p++) {
          const note = (sw.port_notes && sw.port_notes[String(p)]) || '';
          btns += `<button class="pbtn ${note ? 'used' : ''}" onclick="ftPoeReboot('${escH(sw.id)}','${escH(String(sw.name || '').replace(/'/g,''))}',${p})"><b>P${p}</b><div style="font-size:9.5px;color:var(--muted);overflow:hidden;text-overflow:ellipsis;white-space:nowrap">${escH(note || 'Trống')}</div></button>`;
        }
        return `<div class="lux-item">
          <div style="display:flex;justify-content:space-between;align-items:center;gap:8px;flex-wrap:wrap;margin-bottom:8px">
            <div><b>${escH(sw.name)}</b> <span style="color:var(--gold);font-family:monospace">${escH(sw.ip)}</span> <span style="color:var(--muted);font-size:11px">· ${escH(sw.brand)} · ${count} cổng · ${escH(sw.poe_budget_w)}W</span></div>
            <button class="btn" onclick="ftSwOverview('${escH(sw.id)}')">Đọc PoE/Cloud</button>
          </div>
          <div class="ports-grid">${btns}</div>
        </div>`;
      }).join('');
    }
  } catch { notify('Không tải được danh sách hạ tầng'); }
}

async function ftNvrNtp(nvrId) {
  const ntp_host = prompt('Máy chủ NTP (phòng hết pin CMOS):', 'vn.pool.ntp.org');
  if (!ntp_host) return;
  try {
    const r = await fetch('/api/field/nvr-ntp', { method:'POST', headers:{'Content-Type':'application/json',...headers()}, body:JSON.stringify({nvr_id:nvrId, ntp_host:ntp_host.trim(), interval_min:60}) });
    const d = await r.json();
    notify(d.ok ? d.message : (d.error || 'Lỗi bật NTP'));
  } catch { notify('Lỗi kết nối NTP'); }
}
async function ftNvrHdd(nvrId) {
  try {
    const r = await fetch('/api/field/nvr-hdd', { method:'POST', headers:{'Content-Type':'application/json',...headers()}, body:JSON.stringify({nvr_id:nvrId, action:'status'}) });
    const d = await r.json();
    showInfraOut(d.ok ? JSON.stringify(d.hdds || d.raw, null, 2) : ('Lỗi HDD: ' + d.error));
  } catch { notify('Lỗi đọc HDD'); }
}
async function ftNvrDdns(nvrId) {
  try {
    const r = await fetch('/api/field/nvr-ddns', { method:'POST', headers:{'Content-Type':'application/json',...headers()}, body:JSON.stringify({nvr_id:nvrId, action:'get'}) });
    const d = await r.json();
    showInfraOut(d.ok ? JSON.stringify(d.ddns || d.raw, null, 2) : ('Lỗi DDNS: ' + d.error));
  } catch { notify('Lỗi đọc DDNS'); }
}
async function ftNvrXvr(nvrId) {
  try {
    const r = await fetch('/api/field/nvr-xvr-mode', { method:'POST', headers:{'Content-Type':'application/json',...headers()}, body:JSON.stringify({nvr_id:nvrId, action:'get'}) });
    const d = await r.json();
    showInfraOut(d.ok ? JSON.stringify(d.channels, null, 2) : ('Lỗi XVR Mode: ' + d.error));
  } catch { notify('Lỗi đọc chế độ XVR'); }
}
async function ftSwOverview(swId) {
  notify('Đang đọc Switch PoE (Dahua CS/TS)...');
  try {
    const r = await fetch('/api/field/switch-overview', { method:'POST', headers:{'Content-Type':'application/json',...headers()}, body:JSON.stringify({switch_id:swId}) });
    const d = await r.json();
    if (!d.ok) { showInfraOut('Lỗi Switch: ' + d.error); return; }
    const o = d.overview;
    showInfraOut(`Switch ${o.model} (${o.firmware})\nPoE: ${o.used_power_w ?? '-'} / ${o.total_power_w ?? '-'} W\nUptime: ${Math.floor((o.uptime_sec||0)/86400)}d ${Math.floor(((o.uptime_sec||0)%86400)/3600)}h\nCloud: enable=${o.cloud_enable} state=${o.cloud_state} · NTP=${o.ntp_enable}`);
  } catch { notify('Lỗi đọc Switch'); }
}

async function ftScanPorts() {
  const host = document.getElementById('ftIp').value.trim();
  const out = document.getElementById('ftNetOut');
  out.textContent = 'Đang quét 11 cổng CCTV trên ' + host + '...';
  try {
    const r = await fetch('/api/field/port-scan', { method:'POST', headers:{'Content-Type':'application/json',...headers()}, body:JSON.stringify({host}) });
    const d = await r.json();
    if (!d.ok) { out.textContent = 'Lỗi: ' + d.error; return; }
    const open = d.report.ports.filter(p => p.open).map(p => `:${p.port} (${p.service}) - ${p.latency_ms}ms`);
    out.textContent = `Nhận diện: ${d.report.guessed_vendor}\nCổng mở (${open.length}):\n` + (open.length ? open.join('\n') : 'Không có cổng nào mở');
  } catch { out.textContent = 'Lỗi kết nối máy chủ.'; }
}

async function ftPing() {
  const host = document.getElementById('ftIp').value.trim();
  const out = document.getElementById('ftNetOut');
  out.textContent = 'Đang đo Ping 5 gói tới ' + host + '...';
  try {
    const r = await fetch('/api/field/ping', { method:'POST', headers:{'Content-Type':'application/json',...headers()}, body:JSON.stringify({host, count:5}) });
    const d = await r.json();
    if (!d.ok) { out.textContent = 'Lỗi: ' + d.error; return; }
    const p = d.report;
    out.textContent = `${p.method} → ${p.host}\nĐánh giá: ${p.quality}\nNhận: ${p.received}/${p.sent} (Rớt ${p.loss_percent.toFixed(0)}%) · Min/Avg/Max: ${p.min_ms}/${p.avg_ms}/${p.max_ms} ms`;
  } catch { out.textContent = 'Lỗi đo Ping.'; }
}

async function ftNvrAct(nvrId, action) {
  if (action === 'reboot' && !confirm('Khởi động lại đầu thu này?')) return;
  notify('Đang gửi lệnh tới đầu thu...');
  try {
    const r = await fetch('/api/field/nvr-action', { method:'POST', headers:{'Content-Type':'application/json',...headers()}, body:JSON.stringify({nvr_id:nvrId, action}) });
    const d = await r.json();
    notify(d.ok ? d.message : (d.error || 'Lỗi thao tác đầu thu'));
    if (action === 'check') loadFieldInfra();
  } catch { notify('Lỗi kết nối đầu thu'); }
}

async function ftPoeReboot(swId, swName, portNo) {
  if (!confirm(`Reset nguồn PoE cổng P${portNo} trên ${swName}?`)) return;
  notify(`Đang gửi lệnh Reset PoE cổng P${portNo}...`);
  try {
    const r = await fetch('/api/field/poe-reboot', { method:'POST', headers:{'Content-Type':'application/json',...headers()}, body:JSON.stringify({switch_id:swId, port_no:portNo}) });
    const d = await r.json();
    notify(d.ok ? d.message : (d.error || 'Lỗi Reset PoE'));
  } catch { notify('Lỗi gửi lệnh PoE'); }
}

function ftCalcQuick() {
  const n = Math.max(1, Number(document.getElementById('ftCams').value) || 1);
  const mbps = Number(document.getElementById('ftRes').value) || 3;
  const days = Math.max(1, Number(document.getElementById('ftDays').value) || 30);
  const tb = (((n * mbps * 450 * 24) / 1024) * days / 1024 / 0.91).toFixed(2);
  const len = Math.max(1, Number(document.getElementById('ftLen').value) || 40);
  const ohm = Number(document.getElementById('ftWire').value) || 0.188;
  const w = Math.max(2, Number(document.getElementById('ftWatt').value) || 10);
  const drop = (w / 12) * ohm * len;
  const endV = Math.max(0, 12 - drop).toFixed(2);
  document.getElementById('ftCalcOut').textContent =
    `Ổ cứng (${n} cam × ${days} ngày): ~${tb} TB · Băng thông: ${(n * mbps).toFixed(1)} Mbps\n` +
    `Nguồn 12V cuối dây ${len}m: ${endV}V (sụt -${drop.toFixed(2)}V) → ${Number(endV) >= 10.6 ? 'Đạt chuẩn ✓' : 'CẢNH BÁO SỤT ÁP (<10.6V)!'}`;
}

async function ftNvrBuzzer(nvrId) {
  notify('Đang gửi lệnh tắt còi bíp...');
  const r = await fetch('/api/field/nvr-buzzer', { method:'POST', credentials:'same-origin', headers:{'Content-Type':'application/json',...headers()}, body:JSON.stringify({nvr_id:nvrId}) });
  const d = await r.json();
  showInfraOut(d.ok ? d.message : ('Lỗi tắt còi: ' + (d.message || d.error)));
}
async function ftNvrLogs(nvrId) {
  const r = await fetch('/api/field/nvr-logs', { method:'POST', credentials:'same-origin', headers:{'Content-Type':'application/json',...headers()}, body:JSON.stringify({nvr_id:nvrId, max:15}) });
  const d = await r.json();
  showInfraOut(d.ok ? JSON.stringify(d.logs || d.raw, null, 2).slice(0, 1800) : ('Lỗi Log: ' + d.error));
}
async function ftNvrEncode(nvrId) {
  const ch = Number(prompt('Kênh cần đọc Encode (VD: 1):', '1')) || 1;
  const r = await fetch('/api/field/nvr-encode', { method:'POST', credentials:'same-origin', headers:{'Content-Type':'application/json',...headers()}, body:JSON.stringify({nvr_id:nvrId, action:'get', channel:ch}) });
  const d = await r.json();
  showInfraOut(d.ok ? JSON.stringify(d.encode || d.raw, null, 2).slice(0, 1800) : ('Lỗi Encode: ' + d.error));
}
async function ftNvrBackup(nvrId) {
  notify('Đang tải file sao lưu cấu hình đầu thu...');
  const r = await fetch('/api/field/nvr-backup', { method:'POST', credentials:'same-origin', headers:{'Content-Type':'application/json',...headers()}, body:JSON.stringify({nvr_id:nvrId}) });
  const d = await r.json();
  if (!d.ok) { showInfraOut('Lỗi Backup: ' + (d.message || d.error)); return; }
  const bin = atob(d.data_base64 || '');
  const arr = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) arr[i] = bin.charCodeAt(i);
  const url = URL.createObjectURL(new Blob([arr]));
  const a = document.createElement('a'); a.href = url; a.download = d.filename || 'nvr_backup.bin'; a.click();
  setTimeout(() => URL.revokeObjectURL(url), 500);
  showInfraOut(`Đã tải backup ${d.filename} (${d.size_bytes} bytes)`);
}
async function ftNvrCmosCheck(nvrId) {
  notify('Đang kiểm tra lệch giờ / pin CMOS...');
  const r = await fetch('/api/field/nvr-cmos-check', { method:'POST', credentials:'same-origin', headers:{'Content-Type':'application/json',...headers()}, body:JSON.stringify({nvr_id:nvrId}) });
  const d = await r.json();
  showInfraOut(d.ok ? JSON.stringify(d.results, null, 2) : ('Lỗi CMOS check: ' + (d.message || d.error)));
}
async function ftLoadSnapshots() {
  const r = await fetch('/api/field/snapshots', { credentials:'same-origin', headers: headers() });
  const d = await r.json();
  const snaps = d.snapshots || [];
  if (!snaps.length) { showInfraOut('Chưa có snapshot cấu hình nào để rollback.'); return; }
  const lines = snaps.slice(0, 8).map((s, i) => `${i+1}. [${s.ts}] ${s.kind} ${s.target_host} — ${s.summary} (id=${s.id})`);
  const pick = prompt('Snapshots gần đây (nhập ID để Rollback):\n' + lines.join('\n'), '');
  if (pick && pick.trim()) {
    const rb = await fetch('/api/field/rollback', { method:'POST', credentials:'same-origin', headers:{'Content-Type':'application/json',...headers()}, body:JSON.stringify({id: pick.trim()}) });
    const rd = await rb.json();
    showInfraOut(rd.ok ? rd.message : ('Lỗi Rollback: ' + (rd.message || rd.error)));
  } else {
    showInfraOut(lines.join('\n'));
  }
}

loadInfo();
</script>
</body>
</html>
"##;
