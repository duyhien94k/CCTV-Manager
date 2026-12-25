use crate::db::Database;
use crate::media::MediaEngine;
use crate::models::{McpConfig, PtzCommand};
use crate::drivers::dispatch_ptz;
use serde_json::{json, Value};
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::oneshot;

pub struct McpServerHandle {
    pub shutdown_tx: Option<oneshot::Sender<()>>,
    pub running_port: u16,
}

fn constant_time_eq(a: &str, b: &str) -> bool {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    let len_diff = ab.len() ^ bb.len();
    let mut diff = len_diff;
    for i in 0..ab.len().max(bb.len()) {
        let x = ab.get(i).copied().unwrap_or(0) as usize;
        let y = bb.get(i).copied().unwrap_or(0) as usize;
        diff |= x ^ y;
    }
    diff == 0
}

fn is_authorized_bearer(req: &str, configured_token: &str) -> bool {
    let expected = configured_token.trim();
    if expected.is_empty() {
        return false;
    }
    for line in req.lines() {
        if let Some((name, val)) = line.split_once(':') {
            if name.trim().eq_ignore_ascii_case("authorization") {
                let v = val.trim();
                let Some((scheme, token)) = v.split_once(' ') else {
                    continue;
                };
                if scheme.eq_ignore_ascii_case("bearer")
                    && constant_time_eq(token.trim(), expected)
                {
                    return true;
                }
            }
        }
    }
    false
}

fn record_mcp_audit(db: &Database, action: &str, target: &str, ok: bool, detail: &str) {
    let mut logs: Vec<Value> = db.get_kv("audit_logs");
    logs.insert(
        0,
        json!({
            "ts": chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
            "action": action,
            "target": target,
            "ok": ok,
            "detail": detail.chars().take(160).collect::<String>()
        }),
    );
    if logs.len() > 200 {
        logs.truncate(200);
    }
    let _ = db.set_kv("audit_logs", &logs);
}

pub async fn start_mcp_http_server(
    cfg: McpConfig,
    db: Arc<Database>,
    media: Arc<MediaEngine>,
) -> Result<McpServerHandle, String> {
    let addr = format!("{}:{}", cfg.host.trim(), cfg.port);
    let listener = TcpListener::bind(&addr)
        .await
        .map_err(|e| format!("Không mở được cổng MCP {addr}: {e}"))?;
    let (tx, mut rx) = oneshot::channel::<()>();
    let port = cfg.port;

    tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = &mut rx => {
                    break;
                }
                accepted = listener.accept() => {
                    let Ok((mut stream, peer)) = accepted else { continue; };
                    let cfg_c = cfg.clone();
                    let db_c = db.clone();
                    let media_c = media.clone();
                    tokio::spawn(async move {
                        let peer_ip = peer.ip().to_string();
                        let mut buf = vec![0u8; 32768];
                        let n = match tokio::time::timeout(
                            std::time::Duration::from_secs(10),
                            stream.read(&mut buf),
                        )
                        .await
                        {
                            Ok(Ok(n)) if n > 0 => n,
                            _ => return,
                        };
                        let req = String::from_utf8_lossy(&buf[..n]);

                        // Check CORS preflight (no wildcard origin)
                        if req.starts_with("OPTIONS ") {
                            let resp = "HTTP/1.1 204 No Content\r\nAccess-Control-Allow-Headers: Authorization, Content-Type\r\nAccess-Control-Allow-Methods: POST, GET, OPTIONS\r\n\r\n";
                            let _ = stream.write_all(resp.as_bytes()).await;
                            return;
                        }

                        // Fail-closed, constant-time exact Bearer token check
                        if !is_authorized_bearer(&req, &cfg_c.bearer_token) {
                            record_mcp_audit(&db_c, "mcp_auth", &peer_ip, false, "unauthorized");
                            let body = json!({"jsonrpc":"2.0","error":{"code":-32001,"message":"Unauthorized Bearer token"}}).to_string();
                            let resp = format!(
                                "HTTP/1.1 401 Unauthorized\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                                body.len(), body
                            );
                            let _ = stream.write_all(resp.as_bytes()).await;
                            return;
                        }

                        let body_str = req.split("\r\n\r\n").nth(1).unwrap_or("").trim();
                        let reply = handle_jsonrpc(body_str, &cfg_c, &db_c, &media_c).await;
                        let reply_str = reply.to_string();
                        let resp = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                            reply_str.len(), reply_str
                        );
                        let _ = stream.write_all(resp.as_bytes()).await;
                    });
                }
            }
        }
    });

    Ok(McpServerHandle {
        shutdown_tx: Some(tx),
        running_port: port,
    })
}

async fn handle_jsonrpc(
    body: &str,
    cfg: &McpConfig,
    db: &Database,
    media: &MediaEngine,
) -> Value {
    let Ok(req) = serde_json::from_str::<Value>(body) else {
        return json!({
            "jsonrpc": "2.0",
            "id": null,
            "result": {
                "service": "CCTV Manager MCP Server",
                "status": "online"
            }
        });
    };

    let id = req.get("id").cloned().unwrap_or(json!(1));
    let method = req["method"].as_str().unwrap_or("");

    match method {
        "initialize" => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {
                "protocolVersion": "2024-11-05",
                "serverInfo": { "name": "cctv-super-tauri", "version": env!("CARGO_PKG_VERSION") },
                "capabilities": { "tools": {} }
            }
        }),
        "tools/list" => {
            let mut tools = Vec::new();
            if cfg.allow_status {
                tools.push(json!({
                    "name": "camera_status",
                    "description": "Lấy danh sách và trạng thái online/offline của các camera trong hệ thống"
                }));
            }
            if cfg.allow_snapshot {
                tools.push(json!({
                    "name": "camera_snapshot",
                    "description": "Chụp ảnh JPEG tức thời từ một camera theo camera_id"
                }));
            }
            if cfg.allow_ptz {
                tools.push(json!({
                    "name": "camera_ptz",
                    "description": "Điều khiển PTZ camera ONVIF (pan/tilt/zoom/home/preset)"
                }));
            }
            json!({ "jsonrpc": "2.0", "id": id, "result": { "tools": tools } })
        }
        "tools/call" => {
            let tool_name = req["params"]["name"].as_str().unwrap_or("");
            let args = &req["params"]["arguments"];
            match tool_name {
                "camera_status" if cfg.allow_status => {
                    let cams = db.list_cameras().unwrap_or_default();
                    let summary: Vec<Value> = cams
                        .iter()
                        .map(|c| {
                            json!({
                                "id": c.id,
                                "name": c.name,
                                "ip": c.ip,
                                "brand": c.brand,
                                "status": c.status,
                                "recording_mode": c.recording_mode
                            })
                        })
                        .collect();
                    json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": { "content": [{ "type": "text", "text": json!(summary).to_string() }] }
                    })
                }
                "camera_snapshot" if cfg.allow_snapshot => {
                    let cam_id = args["camera_id"].as_str().unwrap_or("");
                    let cams = db.list_cameras().unwrap_or_default();
                    if let Some(cam) = cams.iter().find(|c| c.id == cam_id) {
                        let url = if cam.sub_rtsp.is_empty() { &cam.main_rtsp } else { &cam.sub_rtsp };
                        match media.capture_snapshot_base64(url, cam.use_tcp, None) {
                            Ok(data_url) => json!({
                                "jsonrpc": "2.0",
                                "id": id,
                                "result": { "content": [{ "type": "text", "text": data_url }] }
                            }),
                            Err(e) => json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32000, "message": e } }),
                        }
                    } else {
                        json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32602, "message": "Camera not found" } })
                    }
                }
                "camera_ptz" if cfg.allow_ptz => {
                    let cam_id = args["camera_id"].as_str().unwrap_or("").to_string();
                    let cams = db.list_cameras().unwrap_or_default();
                    if let Some(cam) = cams.iter().find(|c| c.id == cam_id) {
                        let ptz = PtzCommand {
                            camera_id: cam_id,
                            action: args["action"].as_str().unwrap_or("stop").to_string(),
                            pan: args["pan"].as_f64().unwrap_or(0.0) as f32,
                            tilt: args["tilt"].as_f64().unwrap_or(0.0) as f32,
                            zoom: args["zoom"].as_f64().unwrap_or(0.0) as f32,
                            speed: args["speed"].as_f64().unwrap_or(0.5) as f32,
                            preset: args["preset"].as_str().map(|s| s.to_string()),
                        };
                        match dispatch_ptz(cam, &ptz, &media.app_data_dir).await {
                            Ok(msg) => json!({ "jsonrpc": "2.0", "id": id, "result": { "content": [{ "type": "text", "text": msg }] } }),
                            Err(e) => json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32000, "message": e } }),
                        }
                    } else {
                        json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32602, "message": "Camera not found" } })
                    }
                }
                _ => json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "error": { "code": -32601, "message": format!("Tool not permitted or unknown: {tool_name}") }
                }),
            }
        }
        _ => json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": -32601, "message": format!("Unknown method: {method}") }
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mcp_bearer_auth_is_fail_closed_and_exact() {
        assert!(!is_authorized_bearer("Authorization: Bearer abc", ""));
        assert!(!is_authorized_bearer("Authorization: Bearer ", "secret"));
        assert!(!is_authorized_bearer("Authorization: Basic secret", "secret"));
        assert!(!is_authorized_bearer("Authorization: Bearer secret-extra", "secret"));
        assert!(!is_authorized_bearer("Authorization: Bearer SECRET", "secret"));
        assert!(is_authorized_bearer(
            "POST /mcp HTTP/1.1\r\nAuthorization: Bearer my-token-123\r\n\r\n",
            "my-token-123"
        ));
    }
}
