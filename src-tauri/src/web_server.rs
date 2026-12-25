use crate::cloud_quota::CloudQuotaEngine;
use crate::db::Database;
use crate::field_tools;
use crate::media::MediaEngine;
use crate::models::{Camera, PoeSwitchDevice, PtzCommand, WebAppConfig};
use crate::sadp;
use crate::secrets::verify_pin;
use crate::drivers::dispatch_ptz;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::net::{IpAddr, UdpSocket};
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::oneshot;

pub struct WebAppHandle {
    pub shutdown_tx: Option<oneshot::Sender<()>>,
    pub running_port: u16,
    pub lan_access: bool,
    pub auth_required: bool,
}

/// Without a PIN the Web App is a local-only tool. It must never bind the
/// LAN interface merely because an old/default config has `enabled: true`.
pub fn webapp_bind_addr(cfg: &WebAppConfig) -> String {
    if cfg.lan_access_allowed() {
        format!("0.0.0.0:{}", cfg.port)
    } else {
        format!("127.0.0.1:{}", cfg.port)
    }
}

pub fn webapp_urls(cfg: &WebAppConfig) -> Vec<String> {
    if cfg.lan_access_allowed() {
        detect_lan_urls(cfg.port)
    } else {
        vec![format!("http://127.0.0.1:{}", cfg.port)]
    }
}

fn host_without_port(value: &str) -> String {
    let value = value.trim();
    if let Some(rest) = value.strip_prefix('[') {
        if let Some((host, _)) = rest.split_once(']') {
            return host.to_ascii_lowercase();
        }
    }
    value
        .split(':')
        .next()
        .unwrap_or_default()
        .trim()
        .trim_end_matches('.')
        .to_ascii_lowercase()
}

fn is_loopback_host(value: &str) -> bool {
    let host = host_without_port(value);
    host == "localhost"
        || host
            .parse::<IpAddr>()
            .map(|ip| ip.is_loopback())
            .unwrap_or(false)
}

fn origin_host(value: &str) -> Option<String> {
    let rest = value.trim().split_once("://")?.1;
    let authority = rest.split('/').next()?.trim();
    if authority.is_empty() {
        None
    } else {
        Some(authority.to_string())
    }
}

/// Defense in depth for the no-PIN local mode: even if a tunnel/proxy forwards
/// a remote request to loopback, or a browser is tricked into calling the
/// local server cross-origin / via DNS rebinding, it is not treated as a
/// trusted local request. Remote/LAN use requires setting a PIN first.
fn is_local_unauthenticated_request_allowed(
    headers: &HashMap<String, String>,
    peer_ip: &str,
) -> bool {
    let peer_is_loopback = peer_ip
        .parse::<IpAddr>()
        .map(|ip| ip.is_loopback())
        .unwrap_or(false);
    if !peer_is_loopback {
        return false;
    }
    if headers.contains_key("x-forwarded-for")
        || headers.contains_key("cf-connecting-ip")
        || headers.contains_key("forwarded")
        || headers.contains_key("x-real-ip")
    {
        return false;
    }
    if let Some(host) = headers.get("host") {
        if !is_loopback_host(host) {
            return false;
        }
    }
    if let Some(origin) = headers.get("origin") {
        match origin_host(origin) {
            Some(host) if is_loopback_host(&host) => {}
            _ => return false,
        }
    }
    true
}

/// Viewer authorization is deny-by-default: only the read-only viewing
/// surface is listed here. Every other `/api/*` route — including routes
/// added in the future — requires the Admin PIN. PTZ stays available to
/// Viewers only while the global `allow_ptz` toggle is on (checked in the
/// PTZ handler itself).
fn viewer_allowed(method: &str, path: &str) -> bool {
    matches!(
        (method, path),
        ("GET", "/api/auth/me")
            | ("POST", "/api/auth/logout")
            | ("GET", "/api/info")
            | ("GET", "/api/frame.jpeg")
            | ("POST", "/api/webrtc")
            | ("GET", "/api/stream.mp4")
            | ("POST", "/api/ptz")
    )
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
    let lan_access = cfg.lan_access_allowed();
    let auth_required = cfg.has_pin();
    let addr = webapp_bind_addr(&cfg);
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
        lan_access,
        auth_required,
    })
}

fn pct_encode_userinfo(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for b in raw.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn safe_stream_name(cam_id: &str, q: &str) -> Option<String> {
    let id = cam_id.trim();
    if id.is_empty()
        || id.len() > 80
        || !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
    {
        return None;
    }
    let tier = if q == "hd" || q == "main" {
        "main"
    } else {
        "sub"
    };
    Some(format!("{id}_{tier}"))
}

fn build_rtsp_urls(
    brand: &str,
    ip: &str,
    port: u16,
    ch: u16,
    user: &str,
    pass: &str,
) -> (String, String, &'static str) {
    let auth = if pass.is_empty() {
        String::new()
    } else {
        format!("{}:{}@", pct_encode_userinfo(user), pct_encode_userinfo(pass))
    };
    let bl = brand.to_lowercase();
    if bl.contains("hik") || bl.contains("hilook") {
        (
            format!("rtsp://{auth}{ip}:{port}/Streaming/Channels/{ch}01"),
            format!("rtsp://{auth}{ip}:{port}/Streaming/Channels/{ch}02"),
            "isapi",
        )
    } else if bl.contains("ezviz") {
        (
            format!("rtsp://{auth}{ip}:{port}/h264/ch{ch}/main/av_stream"),
            format!("rtsp://{auth}{ip}:{port}/h264/ch{ch}/sub/av_stream"),
            "isapi",
        )
    } else if bl.contains("xmeye") || bl.contains("icsee") || bl.contains("dvrip") {
        let dp = if port == 554 { 34567 } else { port };
        let c0 = ch.saturating_sub(1);
        (
            format!("dvrip://{auth}{ip}:{dp}?channel={c0}&subtype=0"),
            format!("dvrip://{auth}{ip}:{dp}?channel={c0}&subtype=1"),
            "dvrip",
        )
    } else if bl.contains("tapo") {
        (
            format!("rtsp://{auth}{ip}:{port}/stream1"),
            format!("rtsp://{auth}{ip}:{port}/stream2"),
            "onvif",
        )
    } else if bl.contains("unv") || bl.contains("uniview") {
        (
            format!("rtsp://{auth}{ip}:{port}/unicast/c{ch}/s0/live"),
            format!("rtsp://{auth}{ip}:{port}/unicast/c{ch}/s1/live"),
            "onvif",
        )
    } else if bl.contains("hi3510")
        || bl.contains("danale")
        || bl.contains("zesic")
        || bl.contains("j-tech")
        || bl.contains("zosi")
    {
        (
            format!("rtsp://{auth}{ip}:{port}/11"),
            format!("rtsp://{auth}{ip}:{port}/12"),
            "hi3510",
        )
    } else {
        (
            format!("rtsp://{auth}{ip}:{port}/cam/realmonitor?channel={ch}&subtype=0"),
            format!("rtsp://{auth}{ip}:{port}/cam/realmonitor?channel={ch}&subtype=1"),
            "dhip",
        )
    }
}

async fn handle_client(
    mut stream: tokio::net::TcpStream,
    cfg: WebAppConfig,
    db: Arc<Database>,
    media: Arc<MediaEngine>,
    quota: Arc<CloudQuotaEngine>,
) {
    let mut buf = vec![0u8; 32768];
    let n = match tokio::time::timeout(std::time::Duration::from_secs(10), stream.read(&mut buf))
        .await
    {
        Ok(Ok(n)) if n > 0 => n,
        _ => return,
    };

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

    let (path, query_str) = full_target.split_once('?').unwrap_or((full_target, ""));
    let query = parse_query(query_str);
    let peer_ip = stream
        .peer_addr()
        .map(|a| a.ip().to_string())
        .unwrap_or_default();

    // No PIN means local-only. The bind address already enforces this for LAN
    // peers; this guard also covers tunnels/proxies forwarding to loopback,
    // cross-origin browser calls, and DNS-rebinding Host headers. Cloud
    // webhooks keep their dedicated secret check in `ingest_webhook`.
    let is_webhook = method == "POST" && path.starts_with("/api/webhooks/");
    if !cfg.has_pin()
        && !is_webhook
        && !is_local_unauthenticated_request_allowed(&headers, &peer_ip)
    {
        let err = json!({
            "ok": false,
            "error": "PIN_REQUIRED_FOR_LAN",
            "message": "Web App chưa có mã PIN nên chỉ truy cập được trên máy này. Hãy đặt PIN Admin/Viewer để mở truy cập LAN/tunnel."
        })
        .to_string();
        send_bytes(
            &mut stream,
            "403 Forbidden",
            "application/json; charset=utf-8",
            err.as_bytes(),
        )
        .await;
        return;
    }

    if method == "OPTIONS" {
        let resp = "HTTP/1.1 204 No Content\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Headers: Content-Type, Authorization, X-Session-Token, X-Access-Pin\r\nAccess-Control-Allow-Methods: GET, POST, OPTIONS\r\nAccess-Control-Allow-Private-Network: true\r\n\r\n";
        let _ = stream.write_all(resp.as_bytes()).await;
        return;
    }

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
    let auth_required = cfg.has_pin();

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
        } else if verify_pin(pin, admin_pin) {
            Some("admin")
        } else if verify_pin(pin, viewer_pin) {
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
            if verify_pin(legacy_pin, admin_pin) {
                clear_pin_failure(&peer_ip);
                record_audit(&db, "auth_pin_header", &peer_ip, true, "admin");
                session_role = "admin".to_string();
            } else if verify_pin(legacy_pin, viewer_pin) {
                clear_pin_failure(&peer_ip);
                record_audit(&db, "auth_pin_header", &peer_ip, true, "viewer");
                session_role = "viewer".to_string();
            } else {
                record_pin_failure(&peer_ip);
                record_audit(&db, "auth_pin_header", &peer_ip, false, "invalid_pin");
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

    // Deny-by-default: Viewers may only use the read-only viewing surface
    // in `viewer_allowed`. All field/technician tools, inventory, logs,
    // topology, snapshots and every write endpoint require Admin, and a
    // newly added route is Admin-only until explicitly allowlisted.
    let is_admin = session_role == "admin";
    if !is_admin && !viewer_allowed(method, path) {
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
            let Some(stream_name) = safe_stream_name(&cam_id, q) else {
                send_bytes(&mut stream, "400 Bad Request", "text/plain", b"Invalid camera id").await;
                return;
            };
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
            let Some(stream_name) = safe_stream_name(&cam_id, q) else {
                send_bytes(&mut stream, "400 Bad Request", "text/plain", b"Invalid camera id").await;
                return;
            };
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
            let Some(stream_name) = safe_stream_name(&cam_id, q) else {
                send_bytes(&mut stream, "400 Bad Request", "text/plain", b"Invalid camera id").await;
                return;
            };
            let go2rtc_url = format!(
                "http://127.0.0.1:{}/api/stream.mp4?src={}",
                media.go2rtc_port, stream_name
            );
            let client = reqwest::Client::new();
            if let Ok(mut resp) = client.get(&go2rtc_url).send().await {
                if resp.status().is_success() {
                    let ct: String = resp
                        .headers()
                        .get("content-type")
                        .and_then(|v| v.to_str().ok())
                        .unwrap_or("video/mp4")
                        .chars()
                        .filter(|c| !matches!(c, '\r' | '\n'))
                        .collect();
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
            let (main_rtsp, sub_rtsp, proto) =
                build_rtsp_urls(&brand, &ip, rtsp_port, 1, &user, &pass);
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
                let (m, s, _) = build_rtsp_urls(&brand, &ip, port, ch, &user, &pass);
                main_rtsp = m;
                if sub_rtsp.is_empty() {
                    sub_rtsp = s;
                }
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
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\n{cookie_hdr}Cache-Control: no-store\r\nConnection: close\r\n\r\n",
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

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn webapp_is_disabled_and_local_only_by_default() {
        let cfg = WebAppConfig::default();
        assert!(!cfg.enabled);
        assert!(!cfg.has_pin());
        assert_eq!(webapp_bind_addr(&cfg), "127.0.0.1:8088");
        assert_eq!(webapp_urls(&cfg), vec!["http://127.0.0.1:8088"]);
    }

    #[test]
    fn whitespace_pin_does_not_open_lan() {
        let cfg = WebAppConfig {
            enabled: true,
            pin: "   ".to_string(),
            viewer_pin: String::new(),
            ..WebAppConfig::default()
        };
        assert!(!cfg.lan_access_allowed());
        assert_eq!(webapp_bind_addr(&cfg), "127.0.0.1:8088");
    }

    #[test]
    fn admin_or_viewer_pin_allows_lan_bind() {
        let admin = WebAppConfig {
            enabled: true,
            pin: "123456".to_string(),
            ..WebAppConfig::default()
        };
        assert_eq!(webapp_bind_addr(&admin), "0.0.0.0:8088");

        let viewer = WebAppConfig {
            enabled: true,
            viewer_pin: "654321".to_string(),
            ..WebAppConfig::default()
        };
        assert_eq!(webapp_bind_addr(&viewer), "0.0.0.0:8088");
    }

    #[test]
    fn unauthenticated_local_guard_rejects_remote_and_forwarded_requests() {
        assert!(is_local_unauthenticated_request_allowed(
            &headers(&[("host", "127.0.0.1:8088")]),
            "127.0.0.1"
        ));
        assert!(!is_local_unauthenticated_request_allowed(
            &headers(&[("host", "192.168.1.10:8088")]),
            "192.168.1.20"
        ));
        assert!(!is_local_unauthenticated_request_allowed(
            &headers(&[
                ("host", "127.0.0.1:8088"),
                ("x-forwarded-for", "203.0.113.10"),
            ]),
            "127.0.0.1"
        ));
    }

    #[test]
    fn unauthenticated_local_guard_rejects_cross_origin_and_rebinding() {
        assert!(!is_local_unauthenticated_request_allowed(
            &headers(&[
                ("host", "127.0.0.1:8088"),
                ("origin", "https://example.com"),
            ]),
            "127.0.0.1"
        ));
        assert!(!is_local_unauthenticated_request_allowed(
            &headers(&[("host", "attacker.example:8088")]),
            "127.0.0.1"
        ));
        assert!(is_local_unauthenticated_request_allowed(
            &headers(&[
                ("host", "localhost:8088"),
                ("origin", "http://localhost:8088"),
            ]),
            "::1"
        ));
    }

    #[test]
    fn config_snapshots_are_newest_first_and_capped() {
        let dir = std::env::temp_dir().join(format!(
            "cctv-snap-test-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let db = Database::open(&dir).unwrap();
        for i in 0..55 {
            save_config_snapshot(
                &db,
                "nvr_ntp",
                "nvr1",
                "192.168.1.10",
                0,
                json!({"ntp_host": format!("pool{i}.example")}),
                &format!("snap {i}"),
            );
        }
        let snaps: Vec<crate::models::ConfigSnapshot> = db.get_kv("config_snapshots");
        assert_eq!(snaps.len(), 50);
        assert_eq!(snaps[0].summary, "snap 54");
        assert_eq!(snaps[49].summary, "snap 5");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn viewer_allowlist_covers_only_the_viewing_surface() {
        for (method, path) in [
            ("GET", "/api/auth/me"),
            ("POST", "/api/auth/logout"),
            ("GET", "/api/info"),
            ("GET", "/api/frame.jpeg"),
            ("POST", "/api/webrtc"),
            ("GET", "/api/stream.mp4"),
            ("POST", "/api/ptz"),
        ] {
            assert!(viewer_allowed(method, path), "{method} {path}");
        }
    }

    #[test]
    fn viewer_is_denied_field_tools_and_sensitive_reads_by_default() {
        for (method, path) in [
            ("POST", "/api/cameras/save"),
            ("POST", "/api/cameras/delete"),
            ("GET", "/api/field/infra"),
            ("POST", "/api/field/port-scan"),
            ("POST", "/api/field/ping"),
            ("GET", "/api/field/sadp-scan"),
            ("POST", "/api/field/sadp-reset-xml"),
            ("POST", "/api/field/nvr-p2p"),
            ("POST", "/api/field/switch-poe-ports"),
            ("POST", "/api/field/nvr-users"),
            ("POST", "/api/field/nvr-hdd"),
            ("POST", "/api/field/nvr-ddns"),
            ("POST", "/api/field/nvr-encode"),
            ("GET", "/api/field/audit-logs"),
            ("GET", "/api/field/topology"),
            ("GET", "/api/field/snapshots"),
            ("POST", "/api/field/rollback"),
            // A route added tomorrow is Admin-only until allowlisted.
            ("POST", "/api/field/some-future-tool"),
            ("GET", "/api/some-future-read"),
        ] {
            assert!(!viewer_allowed(method, path), "{method} {path}");
        }
    }

    #[test]
    fn stream_name_validation_blocks_injection() {
        assert_eq!(safe_stream_name("cam_12ab", "hd").as_deref(), Some("cam_12ab_main"));
        assert_eq!(safe_stream_name("cam-1", "sub").as_deref(), Some("cam-1_sub"));
        assert!(safe_stream_name("", "sub").is_none());
        assert!(safe_stream_name("cam1&foo=bar", "sub").is_none());
        assert!(safe_stream_name("../api/config", "hd").is_none());
        assert!(safe_stream_name("cam1%26x=1", "sub").is_none());
    }

    #[test]
    fn rtsp_url_builder_percent_encodes_credentials() {
        let (main, sub, proto) =
            build_rtsp_urls("Hikvision", "192.168.1.10", 554, 1, "admin", "p@ss:w/rd#1");
        assert_eq!(proto, "isapi");
        assert_eq!(
            main,
            "rtsp://admin:p%40ss%3Aw%2Frd%231@192.168.1.10:554/Streaming/Channels/101"
        );
        assert_eq!(
            sub,
            "rtsp://admin:p%40ss%3Aw%2Frd%231@192.168.1.10:554/Streaming/Channels/102"
        );
    }
}

const WEB_APP_HTML: &str = include_str!("web_app.html");
