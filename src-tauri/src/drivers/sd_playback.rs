//! Cross-Platform Camera MicroSD / NVR Remote Playback Engine.
//!
//! Supports:
//! - Dahua / IMOU / KBVision via clean-room `cctv-driver-worker` (dynamically loads user's `sdk/dahua/dhnetsdk.dll` or `libdhnetsdk.so`)
//! - Dahua / KBVision Pro via HTTP CGI (`/cgi-bin/mediaFileFind.cgi` + RTSP `/cam/playback`)
//! - Hikvision / HiLook via ISAPI (`/ISAPI/ContentMgmt/search` + RTSP `/Streaming/tracks/...`)
//!
//! Provides a lightweight localhost HTTP fragmented-MP4 streaming server (`127.0.0.1:<ephemeral>`)
//! so WebView2 `<video>` begins playing SD-card clips in ~1–2 seconds without waiting for a full download.

use crate::drivers::digest::build_digest_header;
use crate::media::MediaEngine;
use crate::models::{Camera, ExportClipResult, SdRecordingItem, StorageConfig};
use crate::platform;
use chrono::NaiveDateTime;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

#[derive(Clone)]
pub struct SdStreamJob {
    pub camera: Camera,
    pub start_time: String,
    pub end_time: String,
    pub source_protocol: String,
    pub playback_uri: String,
}

pub struct SdStreamServer {
    port: Mutex<Option<u16>>,
    jobs: Arc<Mutex<HashMap<String, SdStreamJob>>>,
}

impl SdStreamServer {
    pub fn new() -> Self {
        Self {
            port: Mutex::new(None),
            jobs: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub async fn ensure_started(
        &self,
        app_data_dir: PathBuf,
        media: Arc<MediaEngine>,
    ) -> Result<u16, String> {
        if let Some(p) = *self.port.lock().unwrap_or_else(|e| e.into_inner()) {
            return Ok(p);
        }
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .map_err(|e| format!("Không mở được cổng stream thẻ nhớ: {e}"))?;
        let port = listener
            .local_addr()
            .map_err(|e| e.to_string())?
            .port();
        *self.port.lock().unwrap_or_else(|e| e.into_inner()) = Some(port);

        let jobs_map = self.jobs.clone();
        tokio::spawn(async move {
            loop {
                let Ok((stream, _)) = listener.accept().await else {
                    continue;
                };
                let jobs_c = jobs_map.clone();
                let dir_c = app_data_dir.clone();
                let media_c = media.clone();
                tokio::spawn(async move {
                    handle_sd_http_client(stream, jobs_c, dir_c, media_c).await;
                });
            }
        });
        Ok(port)
    }

    pub async fn register_stream(
        &self,
        app_data_dir: PathBuf,
        media: Arc<MediaEngine>,
        job: SdStreamJob,
    ) -> Result<String, String> {
        let port = self.ensure_started(app_data_dir, media).await?;
        let token = uuid::Uuid::new_v4().to_string().replace('-', "");
        {
            let mut map = self.jobs.lock().unwrap_or_else(|e| e.into_inner());
            if map.len() > 24 {
                map.clear();
            }
            map.insert(token.clone(), job);
        }
        Ok(format!("http://127.0.0.1:{port}/sd/play/{token}.mp4"))
    }
}

fn find_worker_binary(app_data_dir: &Path) -> Option<PathBuf> {
    let base_worker = platform::bin_name("cctv-driver-worker");
    let dahua_worker = platform::bin_name("dahua-sdk-worker");

    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("bin").join(&base_worker));
            candidates.push(dir.join(&base_worker));
        }
    }
    candidates.push(app_data_dir.join("drivers").join(&dahua_worker));
    candidates.push(app_data_dir.join("bin").join(&base_worker));
    candidates.into_iter().find(|p| p.exists())
}

static BEST_H264_ENCODER: OnceLock<String> = OnceLock::new();

fn pick_h264_encoder(ffmpeg: &Path) -> &'static str {
    BEST_H264_ENCODER
        .get_or_init(|| {
            let mut cmd = Command::new(ffmpeg);
            cmd.args(["-hide_banner", "-encoders"])
                .stdout(Stdio::piped())
                .stderr(Stdio::null());
            platform::apply_no_window(&mut cmd);
            let out = cmd
                .output()
                .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
                .unwrap_or_default();

            let preferred = if cfg!(target_os = "windows") {
                ["h264_mf", "libx264", "libopenh264", "h264_nvenc", "h264_qsv", "h264_amf"]
            } else if cfg!(target_os = "macos") {
                ["h264_videotoolbox", "libx264", "libopenh264", "h264_mf", "h264_nvenc", "h264_qsv"]
            } else {
                ["libx264", "libopenh264", "h264_vaapi", "h264_nvenc", "h264_qsv", "h264_mf"]
            };
            for enc in preferred {
                if out.contains(enc) {
                    return enc.to_string();
                }
            }
            "libx264".to_string()
        })
        .as_str()
}

fn duration_between(start: &str, end: &str) -> u32 {
    let parse = |s: &str| {
        NaiveDateTime::parse_from_str(s.trim(), "%Y-%m-%d %H:%M:%S")
            .or_else(|_| NaiveDateTime::parse_from_str(&s.trim().replace('T', " "), "%Y-%m-%d %H:%M:%S"))
            .ok()
    };
    if let (Some(a), Some(b)) = (parse(start), parse(end)) {
        let secs = (b - a).num_seconds();
        if secs > 0 {
            return secs as u32;
        }
    }
    0
}

fn query_via_dahua_worker(
    app_data_dir: &Path,
    cam: &Camera,
    date: &str,
) -> Result<Vec<SdRecordingItem>, String> {
    let sdk_root = app_data_dir.join("sdk");
    let has_sdk = sdk_root.join("dahua").join("dhnetsdk.dll").exists()
        || sdk_root.join("dahua").join("libdhnetsdk.so").exists();
    if !has_sdk {
        return Err("Chưa cài thư viện Dahua NetSDK (dhnetsdk.dll / libdhnetsdk.so) trong sdk/dahua/".to_string());
    }
    let Some(worker) = find_worker_binary(app_data_dir) else {
        return Err("Không tìm thấy tiến trình cầu nối cctv-driver-worker".to_string());
    };

    let mut cmd = Command::new(&worker);
    cmd.env("CCTV_SDK_ROOT", &sdk_root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    platform::apply_no_window(&mut cmd);

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Không chạy được cầu nối đọc thẻ nhớ: {e}"))?;

    let req = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "query_sd_records",
        "params": {
            "ip": cam.ip,
            "port": 37777,
            "username": cam.username,
            "password": cam.password,
            "channel": cam.channel.max(1),
            "date": date
        }
    });
    if let Some(mut stdin) = child.stdin.take() {
        let _ = writeln!(stdin, "{}", req);
        let _ = stdin.flush();
    }

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "Cầu nối không mở stdout".to_string())?;
    let mut reader = BufReader::new(stdout);
    let mut line = String::new();
    reader
        .read_line(&mut line)
        .map_err(|e| format!("Lỗi đọc danh sách thẻ nhớ: {e}"))?;
    let _ = child.wait();

    let val: serde_json::Value = serde_json::from_str(line.trim())
        .map_err(|e| format!("Phản hồi đọc thẻ nhớ không hợp lệ: {e}"))?;
    if let Some(err) = val.get("error") {
        return Err(err.as_str().unwrap_or("Lỗi đọc thẻ nhớ từ camera").to_string());
    }

    let mut out = Vec::new();
    if let Some(arr) = val["result"]["records"].as_array() {
        for (idx, r) in arr.iter().enumerate() {
            let start_time = r["start_time"].as_str().unwrap_or_default().to_string();
            let end_time = r["end_time"].as_str().unwrap_or_default().to_string();
            let filename = r["filename"].as_str().unwrap_or_default().to_string();
            let size_kb = r["size_kb"].as_u64().unwrap_or(0);
            let rec_type = r["rec_type"].as_str().unwrap_or("motion").to_string();
            let ch = r["channel"].as_u64().unwrap_or(cam.channel.max(1) as u64) as u16;
            out.push(SdRecordingItem {
                id: format!("sd_{}_{}_{}", cam.id, date, idx),
                camera_id: cam.id.clone(),
                camera_name: cam.name.clone(),
                channel: ch,
                duration_sec: duration_between(&start_time, &end_time),
                start_time,
                end_time,
                size_bytes: size_kb * 1024,
                rec_type,
                filename,
                source_protocol: "dahua_sdk".to_string(),
                playback_uri: String::new(),
            });
        }
    }
    Ok(out)
}

async fn query_via_hikvision_isapi(cam: &Camera, date: &str) -> Result<Vec<SdRecordingItem>, String> {
    let port = if cam.onvif_port > 0 { cam.onvif_port } else { 80 };
    let path = "/ISAPI/ContentMgmt/search";
    let url = format!("http://{}:{}{}", cam.ip, port, path);
    let track_id = cam.channel.max(1) * 100 + 1;
    let body = format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<CMSearchDescription>
  <searchID>{}</searchID>
  <trackList><trackID>{track_id}</trackID></trackList>
  <timeSpanList>
    <timeSpan>
      <startTime>{date}T00:00:00Z</startTime>
      <endTime>{date}T23:59:59Z</endTime>
    </timeSpan>
  </timeSpanList>
  <maxResults>100</maxResults>
  <searchResultPostion>0</searchResultPostion>
</CMSearchDescription>"#,
        uuid::Uuid::new_v4()
    );

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .build()
        .map_err(|e| e.to_string())?;

    let r1 = client
        .post(&url)
        .header("Content-Type", "application/xml")
        .body(body.clone())
        .send()
        .await
        .map_err(|e| e.to_string())?;

    let text = if r1.status().as_u16() == 401 {
        let hdr = r1
            .headers()
            .get("www-authenticate")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        if hdr.is_empty() {
            return Err("Hikvision ISAPI không trả Digest challenge".to_string());
        }
        let auth = build_digest_header("POST", path, &cam.username, &cam.password, hdr);
        let r2 = client
            .post(&url)
            .header("Content-Type", "application/xml")
            .header("Authorization", auth)
            .body(body)
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if !r2.status().is_success() {
            return Err(format!("Hikvision ISAPI HTTP {}", r2.status().as_u16()));
        }
        r2.text().await.unwrap_or_default()
    } else if r1.status().is_success() {
        r1.text().await.unwrap_or_default()
    } else {
        return Err(format!("Hikvision ISAPI HTTP {}", r1.status().as_u16()));
    };

    let mut out = Vec::new();
    for (idx, chunk) in text.split("<searchMatchItem>").skip(1).enumerate() {
        let extract_tag = |tag: &str| -> String {
            let open = format!("<{tag}>");
            let close = format!("</{tag}>");
            if let Some(a) = chunk.find(&open) {
                let rest = &chunk[a + open.len()..];
                if let Some(b) = rest.find(&close) {
                    return rest[..b].trim().to_string();
                }
            }
            String::new()
        };
        let st_raw = extract_tag("startTime").replace('T', " ").trim_end_matches('Z').to_string();
        let en_raw = extract_tag("endTime").replace('T', " ").trim_end_matches('Z').to_string();
        let uri_raw = extract_tag("playbackURI").replace("&amp;", "&");
        if st_raw.is_empty() || uri_raw.is_empty() {
            continue;
        }
        let auth_prefix = crate::drivers::build_auth_prefix(&cam.username, &cam.password);
        let authed_uri = if !auth_prefix.is_empty() && uri_raw.starts_with("rtsp://") && !uri_raw.contains('@') {
            uri_raw.replacen("rtsp://", &format!("rtsp://{auth_prefix}"), 1)
        } else {
            uri_raw
        };
        out.push(SdRecordingItem {
            id: format!("sd_hik_{}_{}_{}", cam.id, date, idx),
            camera_id: cam.id.clone(),
            camera_name: cam.name.clone(),
            channel: cam.channel.max(1),
            duration_sec: duration_between(&st_raw, &en_raw),
            start_time: st_raw,
            end_time: en_raw,
            size_bytes: 0,
            rec_type: "motion".to_string(),
            filename: format!("track_{track_id}_{idx}"),
            source_protocol: "hikvision_isapi".to_string(),
            playback_uri: authed_uri,
        });
    }
    Ok(out)
}

async fn query_via_dahua_cgi(cam: &Camera, date: &str) -> Result<Vec<SdRecordingItem>, String> {
    let port = if cam.onvif_port > 0 { cam.onvif_port } else { 80 };
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(4))
        .build()
        .map_err(|e| e.to_string())?;

    let get_digest = |path: String| {
        let client = client.clone();
        let ip = cam.ip.clone();
        let user = cam.username.clone();
        let pass = cam.password.clone();
        async move {
            let url = format!("http://{ip}:{port}{path}");
            let r1 = client.get(&url).send().await.map_err(|e| e.to_string())?;
            if r1.status().as_u16() == 401 {
                let hdr = r1
                    .headers()
                    .get("www-authenticate")
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("");
                if hdr.is_empty() {
                    return Err("No digest".to_string());
                }
                let auth = build_digest_header("GET", &path, &user, &pass, hdr);
                let r2 = client
                    .get(&url)
                    .header("Authorization", auth)
                    .send()
                    .await
                    .map_err(|e| e.to_string())?;
                if !r2.status().is_success() {
                    return Err(format!("HTTP {}", r2.status().as_u16()));
                }
                Ok(r2.text().await.unwrap_or_default())
            } else if r1.status().is_success() {
                Ok(r1.text().await.unwrap_or_default())
            } else {
                Err(format!("HTTP {}", r1.status().as_u16()))
            }
        }
    };

    let created = get_digest("/cgi-bin/mediaFileFind.cgi?action=factory.create".to_string()).await?;
    let obj_id = created
        .lines()
        .find_map(|l| l.strip_prefix("result="))
        .map(|s| s.trim().to_string())
        .ok_or_else(|| "Dahua CGI không hỗ trợ mediaFileFind".to_string())?;

    let ch = cam.channel.max(1);
    let find_path = format!(
        "/cgi-bin/mediaFileFind.cgi?action=findFile&object={obj_id}&condition.Channel={ch}&condition.StartTime={date}%2000:00:00&condition.EndTime={date}%2023:59:59&condition.Types[0]=dav&condition.Types[1]=mp4"
    );
    let _ = get_digest(find_path).await?;
    let list_txt = get_digest(format!(
        "/cgi-bin/mediaFileFind.cgi?action=findNextFile&object={obj_id}&count=100"
    ))
    .await?;
    let _ = get_digest(format!(
        "/cgi-bin/mediaFileFind.cgi?action=destroy&object={obj_id}"
    ))
    .await;

    let mut rows: HashMap<usize, HashMap<String, String>> = HashMap::new();
    for line in list_txt.lines() {
        if let Some(rest) = line.strip_prefix("items[") {
            if let Some((idx_s, kv)) = rest.split_once("].") {
                if let (Ok(idx), Some((k, v))) = (idx_s.parse::<usize>(), kv.split_once('=')) {
                    rows.entry(idx)
                        .or_default()
                        .insert(k.trim().to_string(), v.trim().to_string());
                }
            }
        }
    }

    let mut indices: Vec<usize> = rows.keys().copied().collect();
    indices.sort_unstable();
    let auth_prefix = crate::drivers::build_auth_prefix(&cam.username, &cam.password);
    let mut out = Vec::new();
    for idx in indices {
        let m = &rows[&idx];
        let start_time = m.get("StartTime").cloned().unwrap_or_default();
        let end_time = m.get("EndTime").cloned().unwrap_or_default();
        if start_time.is_empty() {
            continue;
        }
        let filename = m.get("FilePath").cloned().unwrap_or_default();
        let size_bytes = m.get("Length").and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
        let flags = m.get("Flags[0]").cloned().unwrap_or_default().to_lowercase();
        let rec_type = if flags.contains("event") || filename.contains("[M]") {
            "motion".to_string()
        } else {
            "24x7".to_string()
        };
        let st_rtsp = start_time.replace(['-', ':', ' '], "_");
        let en_rtsp = end_time.replace(['-', ':', ' '], "_");
        let rtsp_uri = format!(
            "rtsp://{auth_prefix}{}:{}/cam/playback?channel={ch}&subtype=0&starttime={st_rtsp}&endtime={en_rtsp}",
            cam.ip, cam.port
        );
        out.push(SdRecordingItem {
            id: format!("sd_cgi_{}_{}_{}", cam.id, date, idx),
            camera_id: cam.id.clone(),
            camera_name: cam.name.clone(),
            channel: ch,
            duration_sec: duration_between(&start_time, &end_time),
            start_time,
            end_time,
            size_bytes,
            rec_type,
            filename,
            source_protocol: "dahua_cgi".to_string(),
            playback_uri: rtsp_uri,
        });
    }
    Ok(out)
}

/// Searches recordings stored on the camera's onboard MicroSD card / NVR disk.
pub async fn query_camera_sd_records(
    app_data_dir: &Path,
    cam: &Camera,
    date: &str,
) -> Result<Vec<SdRecordingItem>, String> {
    let b = cam.brand.to_lowercase();
    if b.contains("hik") || b.contains("hilook") {
        return query_via_hikvision_isapi(cam, date).await;
    }

    // Dahua / IMOU / KBVision: prefer Dahua NetSDK worker (works on IMOU Wi-Fi!), fallback to HTTP CGI
    let dir_c = app_data_dir.to_path_buf();
    let cam_c = cam.clone();
    let date_c = date.to_string();
    let sdk_res = tokio::task::spawn_blocking(move || query_via_dahua_worker(&dir_c, &cam_c, &date_c))
        .await
        .map_err(|e| e.to_string())?;
    match sdk_res {
        Ok(list) => Ok(list),
        Err(sdk_err) => {
            if let Ok(cgi_list) = query_via_dahua_cgi(cam, date).await {
                return Ok(cgi_list);
            }
            Err(sdk_err)
        }
    }
}

async fn handle_sd_http_client(
    mut stream: tokio::net::TcpStream,
    jobs: Arc<Mutex<HashMap<String, SdStreamJob>>>,
    app_data_dir: PathBuf,
    media: Arc<MediaEngine>,
) {
    let mut buf = [0u8; 4096];
    let Ok(n) = stream.read(&mut buf).await else { return; };
    if n == 0 {
        return;
    }
    let req = String::from_utf8_lossy(&buf[..n]);
    let target = req
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .unwrap_or("/");

    let token = target
        .strip_prefix("/sd/play/")
        .map(|s| s.split('.').next().unwrap_or(s))
        .unwrap_or("");

    let job = jobs.lock().unwrap_or_else(|e| e.into_inner()).get(token).cloned();
    let Some(job) = job else {
        let _ = stream
            .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .await;
        return;
    };

    let Some(ffmpeg) = media.resolve_binary("ffmpeg.exe") else {
        let _ = stream
            .write_all(b"HTTP/1.1 500 Internal Server Error\r\nContent-Length: 0\r\n\r\n")
            .await;
        return;
    };
    let h264_enc = pick_h264_encoder(&ffmpeg);

    let mut worker_child: Option<std::process::Child> = None;
    let mut ff_child = if job.source_protocol == "dahua_sdk" {
        let Some(worker) = find_worker_binary(&app_data_dir) else {
            let _ = stream
                .write_all(b"HTTP/1.1 500 Internal Server Error\r\nContent-Length: 0\r\n\r\n")
                .await;
            return;
        };
        let mut wcmd = Command::new(&worker);
        wcmd.arg("--stream-sd")
            .env("CCTV_SDK_ROOT", app_data_dir.join("sdk"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        platform::apply_no_window(&mut wcmd);
        let Ok(mut w) = wcmd.spawn() else { return; };

        let payload = serde_json::json!({
            "ip": job.camera.ip,
            "port": 37777,
            "username": job.camera.username,
            "password": job.camera.password,
            "channel": job.camera.channel.max(1),
            "start_time": job.start_time,
            "end_time": job.end_time,
        });
        if let Some(mut w_in) = w.stdin.take() {
            let _ = writeln!(w_in, "{}", payload);
            let _ = w_in.flush();
        }
        let Some(w_out) = w.stdout.take() else {
            let _ = w.kill();
            return;
        };
        worker_child = Some(w);

        let mut fcmd = Command::new(&ffmpeg);
        fcmd.args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-fflags",
            "+genpts+nobuffer",
            "-f",
            "dhav",
            "-i",
            "pipe:0",
            "-vf",
            "scale='min(1280,iw)':-2",
            "-c:v",
            h264_enc,
            "-b:v",
            "2000k",
            "-g",
            "25",
            "-c:a",
            "aac",
            "-b:a",
            "96k",
            "-movflags",
            "frag_keyframe+empty_moov+default_base_moof",
            "-f",
            "mp4",
            "pipe:1",
        ])
        .stdin(Stdio::from(w_out))
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
        platform::apply_no_window(&mut fcmd);
        match fcmd.spawn() {
            Ok(c) => c,
            Err(_) => {
                if let Some(mut wc) = worker_child {
                    let _ = wc.kill();
                    let _ = wc.wait();
                }
                return;
            }
        }
    } else {
        let mut fcmd = Command::new(&ffmpeg);
        fcmd.args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-rtsp_transport",
            "tcp",
            "-i",
            &job.playback_uri,
            "-vf",
            "scale='min(1280,iw)':-2",
            "-c:v",
            h264_enc,
            "-b:v",
            "2000k",
            "-g",
            "25",
            "-c:a",
            "aac",
            "-movflags",
            "frag_keyframe+empty_moov+default_base_moof",
            "-f",
            "mp4",
            "pipe:1",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
        platform::apply_no_window(&mut fcmd);
        match fcmd.spawn() {
            Ok(c) => c,
            Err(_) => return,
        }
    };

    let Some(ff_out) = ff_child.stdout.take() else {
        let _ = ff_child.kill();
        if let Some(mut wc) = worker_child {
            let _ = wc.kill();
        }
        return;
    };

    let headers = "HTTP/1.1 200 OK\r\n\
Content-Type: video/mp4\r\n\
Transfer-Encoding: chunked\r\n\
Access-Control-Allow-Origin: *\r\n\
Cache-Control: no-store\r\n\
Connection: close\r\n\r\n";
    if stream.write_all(headers.as_bytes()).await.is_err() {
        let _ = ff_child.kill();
        if let Some(mut wc) = worker_child {
            let _ = wc.kill();
        }
        return;
    }

    // Bridge blocking stdout pipe into async tokio channel so client disconnect kills processes immediately
    let (tx, mut rx) = tokio::sync::mpsc::channel::<Vec<u8>>(16);
    std::thread::spawn(move || {
        let mut r = ff_out;
        let mut chunk = vec![0u8; 32768];
        loop {
            match r.read(&mut chunk) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    if tx.blocking_send(chunk[..n].to_vec()).is_err() {
                        break;
                    }
                }
            }
        }
    });

    while let Some(data) = rx.recv().await {
        let head = format!("{:x}\r\n", data.len());
        if stream.write_all(head.as_bytes()).await.is_err()
            || stream.write_all(&data).await.is_err()
            || stream.write_all(b"\r\n").await.is_err()
        {
            break;
        }
    }
    let _ = stream.write_all(b"0\r\n\r\n").await;
    let _ = stream.flush().await;

    let _ = ff_child.kill();
    let _ = ff_child.wait();
    if let Some(mut wc) = worker_child {
        let _ = wc.kill();
        let _ = wc.wait();
    }
}

/// Downloads & saves an SD-card clip directly to an MP4 file on disk with a SHA-256 evidence digest.
pub fn export_sd_clip_sync(
    app_data_dir: &Path,
    media: &MediaEngine,
    storage_cfg: &StorageConfig,
    job: &SdStreamJob,
) -> Result<ExportClipResult, String> {
    let ffmpeg = media
        .resolve_binary("ffmpeg.exe")
        .ok_or_else(|| "Không tìm thấy ffmpeg để lưu clip MP4".to_string())?;
    let h264_enc = pick_h264_encoder(&ffmpeg);

    let out_dir = media.get_recordings_dir(storage_cfg).join("sd_exports");
    std::fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;
    let safe_cam: String = job
        .camera
        .name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    let safe_st = job.start_time.replace(['-', ':', ' '], "_");
    let out_path = out_dir.join(format!("SD_{safe_cam}_{safe_st}.mp4"));

    if job.source_protocol == "dahua_sdk" {
        let worker = find_worker_binary(app_data_dir)
            .ok_or_else(|| "Không tìm thấy cctv-driver-worker".to_string())?;
        let mut wcmd = Command::new(&worker);
        wcmd.arg("--stream-sd")
            .env("CCTV_SDK_ROOT", app_data_dir.join("sdk"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        platform::apply_no_window(&mut wcmd);
        let mut w = wcmd.spawn().map_err(|e| e.to_string())?;
        let payload = serde_json::json!({
            "ip": job.camera.ip,
            "port": 37777,
            "username": job.camera.username,
            "password": job.camera.password,
            "channel": job.camera.channel.max(1),
            "start_time": job.start_time,
            "end_time": job.end_time,
        });
        if let Some(mut w_in) = w.stdin.take() {
            let _ = writeln!(w_in, "{}", payload);
            let _ = w_in.flush();
        }
        let w_out = w
            .stdout
            .take()
            .ok_or_else(|| "Không mở được luồng dữ liệu từ thẻ nhớ".to_string())?;

        let mut fcmd = Command::new(&ffmpeg);
        fcmd.args([
            "-y",
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "dhav",
            "-i",
            "pipe:0",
            "-c:v",
            h264_enc,
            "-b:v",
            "2500k",
            "-c:a",
            "aac",
            "-movflags",
            "+faststart",
        ])
        .arg(&out_path)
        .stdin(Stdio::from(w_out))
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
        platform::apply_no_window(&mut fcmd);
        let out = fcmd.output().map_err(|e| e.to_string())?;
        let _ = w.kill();
        let _ = w.wait();
        if !out.status.success() || !out_path.exists() {
            let err = String::from_utf8_lossy(&out.stderr);
            return Err(format!("Lưu clip thẻ nhớ thất bại: {err}"));
        }
    } else {
        let mut fcmd = Command::new(&ffmpeg);
        fcmd.args([
            "-y",
            "-hide_banner",
            "-loglevel",
            "error",
            "-rtsp_transport",
            "tcp",
            "-i",
            &job.playback_uri,
            "-c:v",
            h264_enc,
            "-b:v",
            "2500k",
            "-c:a",
            "aac",
            "-movflags",
            "+faststart",
        ])
        .arg(&out_path)
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
        platform::apply_no_window(&mut fcmd);
        let out = fcmd.output().map_err(|e| e.to_string())?;
        if !out.status.success() || !out_path.exists() {
            let err = String::from_utf8_lossy(&out.stderr);
            return Err(format!("Lưu clip thẻ nhớ thất bại: {err}"));
        }
    }

    let bytes = std::fs::read(&out_path).map_err(|e| e.to_string())?;
    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    let sha256 = hex::encode(hasher.finalize());
    Ok(ExportClipResult {
        output_path: out_path.to_string_lossy().to_string(),
        sha256,
        size_bytes: bytes.len() as u64,
    })
}
