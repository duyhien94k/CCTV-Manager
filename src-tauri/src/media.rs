use crate::models::{BinaryStatus, Camera, ExportClipResult, ProbeResult, RecordingSegment, StorageConfig};
use crate::platform;
use base64::Engine;
use chrono::Local;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;

pub struct MediaEngine {
    pub go2rtc_port: u16,
    pub go2rtc_rtsp_port: u16,
    pub go2rtc_proc: Mutex<Option<Child>>,
    pub recorders: Mutex<HashMap<String, Child>>,
    pub mpv_players: Mutex<Vec<Child>>,
    pub cached_gpu_encoders: Mutex<Option<Vec<String>>>,
    pub custom_ffmpeg: Mutex<String>,
    pub custom_go2rtc: Mutex<String>,
    pub app_data_dir: PathBuf,
}

impl MediaEngine {
    pub fn new(app_data_dir: PathBuf) -> Self {
        let port = pick_free_port(19840).unwrap_or(19840);
        let rtsp_port = pick_free_port(18554).unwrap_or(18554);
        Self {
            go2rtc_port: port,
            go2rtc_rtsp_port: rtsp_port,
            go2rtc_proc: Mutex::new(None),
            recorders: Mutex::new(HashMap::new()),
            mpv_players: Mutex::new(Vec::new()),
            cached_gpu_encoders: Mutex::new(None),
            custom_ffmpeg: Mutex::new(String::new()),
            custom_go2rtc: Mutex::new(String::new()),
            app_data_dir,
        }
    }

    pub fn set_custom_paths(&self, ffmpeg: String, go2rtc: String) {
        *self.custom_ffmpeg.lock().unwrap_or_else(|e| e.into_inner()) = ffmpeg;
        *self.custom_go2rtc.lock().unwrap_or_else(|e| e.into_inner()) = go2rtc;
    }

    pub fn resolve_binary(&self, name: &str) -> Option<PathBuf> {
        let plat_name = platform::bin_name(name);
        // 1. Custom path
        if name.starts_with("ffmpeg") {
            let custom = self.custom_ffmpeg.lock().unwrap_or_else(|e| e.into_inner()).clone();
            if !custom.is_empty() && Path::new(&custom).exists() {
                return Some(PathBuf::from(custom));
            }
        }
        if name.starts_with("go2rtc") {
            let custom = self.custom_go2rtc.lock().unwrap_or_else(|e| e.into_inner()).clone();
            if !custom.is_empty() && Path::new(&custom).exists() {
                return Some(PathBuf::from(custom));
            }
        }

        // 2. Alongside current exe (., ./bin, ./resources)
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                for candidate in [
                    dir.join(&plat_name),
                    dir.join("bin").join(&plat_name),
                    dir.join("bin").join("mpv").join(&plat_name),
                    dir.join("resources").join(&plat_name),
                ] {
                    if candidate.exists() {
                        return Some(candidate);
                    }
                }
            }
        }

        // 3. App data / user bin directory or optional CCTV_MANAGER_BIN_DIR env override
        for app_bin in [
            self.app_data_dir.join("bin").join(&plat_name),
            self.app_data_dir.join("bin").join("mpv").join(&plat_name),
        ] {
            if app_bin.exists() {
                return Some(app_bin);
            }
        }
        if let Ok(env_dir) = std::env::var("CCTV_MANAGER_BIN_DIR") {
            let p = PathBuf::from(env_dir).join(&plat_name);
            if p.exists() {
                return Some(p);
            }
        }
        if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
            let p = PathBuf::from(&local_app).join("CCTV-Manager").join("bin").join(&plat_name);
            if p.exists() {
                return Some(p);
            }
        }

        // 4. Cross-platform PATH lookup
        platform::find_in_path(&plat_name)
    }

    pub fn get_sdk_dir(&self) -> PathBuf {
        let local_sdk = self.app_data_dir.join("sdk");
        let _ = std::fs::create_dir_all(local_sdk.join("hikvision"));
        let _ = std::fs::create_dir_all(local_sdk.join("dahua"));
        local_sdk
    }

    pub fn detect_gpu_encoders(&self) -> Vec<String> {
        {
            let guard = self.cached_gpu_encoders.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(ref cached) = *guard {
                return cached.clone();
            }
        }
        let mut found = Vec::new();
        if let Some(ff) = self.resolve_binary("ffmpeg.exe") {
            let mut cmd = Command::new(&ff);
            cmd.args(["-hide_banner", "-encoders"]);
            platform::apply_no_window(&mut cmd);
            if let Ok(out) = cmd.output() {
                let txt = String::from_utf8_lossy(&out.stdout);
                let checks = [
                    ("h264_nvenc", "NVIDIA CUDA (h264_nvenc)"),
                    ("h264_qsv", "Intel QuickSync (h264_qsv)"),
                    ("h264_amf", "AMD AMF (h264_amf)"),
                    ("h264_mf", "Windows DXVA2/MF (h264_mf)"),
                    ("h264_vaapi", "Linux VA-API (h264_vaapi)"),
                    ("h264_videotoolbox", "Apple VideoToolbox"),
                ];
                for (enc, label) in checks {
                    if txt.contains(enc) {
                        found.push(label.to_string());
                    }
                }
            }
        }
        *self.cached_gpu_encoders.lock().unwrap_or_else(|e| e.into_inner()) = Some(found.clone());
        found
    }

    pub fn invalidate_gpu_cache(&self) {
        *self.cached_gpu_encoders.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }

    pub fn binary_status(&self) -> BinaryStatus {
        let go2rtc_pb = self.resolve_binary("go2rtc.exe");
        let go2rtc_version = go2rtc_pb
            .as_ref()
            .and_then(|p| {
                let mut cmd = Command::new(p);
                cmd.arg("--version");
                platform::apply_no_window(&mut cmd);
                cmd.output().ok()
            })
            .map(|o| {
                let txt = format!(
                    "{} {}",
                    String::from_utf8_lossy(&o.stdout),
                    String::from_utf8_lossy(&o.stderr)
                );
                // Extract version token like "1.11.0" from "go2rtc version 1.11.0 (085d6ab)..."
                txt.split_whitespace()
                    .find(|tok| tok.chars().next().is_some_and(|c| c.is_ascii_digit()) && tok.contains('.'))
                    .map(|v| format!("v{}", v.trim_start_matches('v')))
                    .unwrap_or_default()
            })
            .unwrap_or_default();
        let go2rtc_path = go2rtc_pb.map(|p| p.to_string_lossy().to_string());
        let ffmpeg_path = self.resolve_binary("ffmpeg.exe").map(|p| p.to_string_lossy().to_string());
        let ffprobe_path = self.resolve_binary("ffprobe.exe").map(|p| p.to_string_lossy().to_string());
        let mpv_pb = self.resolve_binary("mpv.exe");
        let mpv_version = mpv_pb
            .as_ref()
            .and_then(|p| {
                let mut cmd = Command::new(p);
                cmd.arg("--version");
                platform::apply_no_window(&mut cmd);
                cmd.output().ok()
            })
            .map(|o| {
                String::from_utf8_lossy(&o.stdout)
                    .lines()
                    .next()
                    .unwrap_or_default()
                    .split_whitespace()
                    .nth(1)
                    .unwrap_or_default()
                    .trim()
                    .to_string()
            })
            .unwrap_or_default();
        let mpv_path = mpv_pb.map(|p| p.to_string_lossy().to_string());
        let gpu_encoders = self.detect_gpu_encoders();
        let sdk_dir = self.get_sdk_dir();
        let hikvision_sdk_ready = sdk_dir.join("hikvision").join("HCNetSDK.dll").exists()
            || sdk_dir.join("hikvision").join("libhcnetsdk.so").exists();
        let dahua_sdk_ready = sdk_dir.join("dahua").join("dhnetsdk.dll").exists()
            || sdk_dir.join("dahua").join("libdhnetsdk.so").exists();

        let running = self.is_go2rtc_running();
        BinaryStatus {
            go2rtc_path,
            go2rtc_version,
            ffmpeg_path,
            ffprobe_path,
            mpv_path,
            mpv_version,
            gpu_encoders,
            go2rtc_port: self.go2rtc_port,
            go2rtc_running: running,
            hikvision_sdk_ready,
            dahua_sdk_ready,
            sdk_dir: sdk_dir.to_string_lossy().to_string(),
        }
    }

    pub fn is_go2rtc_running(&self) -> bool {
        let mut guard = self.go2rtc_proc.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(child) = guard.as_mut() {
            match child.try_wait() {
                Ok(None) => return true,
                _ => {
                    *guard = None;
                }
            }
        }
        false
    }

    pub fn start_go2rtc(&self) -> Result<u16, String> {
        if self.is_go2rtc_running() {
            return Ok(self.go2rtc_port);
        }
        let bin = self
            .resolve_binary("go2rtc.exe")
            .ok_or_else(|| "Không tìm thấy go2rtc.exe trên hệ thống".to_string())?;

        let cfg_path = self.app_data_dir.join("go2rtc.yaml");
        let ffmpeg_line = self
            .resolve_binary("ffmpeg.exe")
            .map(|p| {
                let norm = p.to_string_lossy().replace('\\', "/");
                format!(
                    "ffmpeg:\n  bin: \"{norm}\"\n  h264/cuda: \"-c:v h264_nvenc -g 50 -bf 0 -profile:v baseline -level:v auto -preset:v p2 -tune:v ll\"\n  h264/qsv: \"-c:v h264_qsv -g 50 -bf 0 -profile:v baseline\"\n  h264/amf: \"-c:v h264_amf -g 50 -bf 0 -profile:v baseline -usage ultralowlatency\"\n  h264/dxva2: \"-c:v h264_mf -g 50 -bf 0 -profile:v baseline\"\n  h264/vaapi: \"-c:v h264_vaapi -g 50 -bf 0 -profile:v constrained_baseline\"\n"
                )
            })
            .unwrap_or_default();

        let cfg_content = format!(
            "api:\n  listen: \"127.0.0.1:{}\"\n  origin: \"*\"\nrtsp:\n  listen: \"127.0.0.1:{}\"\nwebrtc:\n  listen: \":0\"\n{}",
            self.go2rtc_port, self.go2rtc_rtsp_port, ffmpeg_line
        );
        std::fs::write(&cfg_path, cfg_content).map_err(|e| e.to_string())?;

        let mut cmd = Command::new(&bin);
        cmd.arg("-config")
            .arg(&cfg_path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        platform::apply_no_window(&mut cmd);
        let child = cmd
            .spawn()
            .map_err(|e| format!("Khởi động go2rtc thất bại: {e}"))?;

        *self.go2rtc_proc.lock().unwrap_or_else(|e| e.into_inner()) = Some(child);
        Ok(self.go2rtc_port)
    }

    pub async fn sync_camera_to_go2rtc(&self, cam: &Camera) -> Result<(), String> {
        let _ = self.start_go2rtc();
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(3))
            .build()
            .map_err(|e| e.to_string())?;

        let main_name = format!("{}_main", cam.id);
        let sub_name = format!("{}_sub", cam.id);

        if !cam.main_rtsp.trim().is_empty() {
            let clean_main = sanitize_rtsp_url(cam.main_rtsp.trim());
            let is_hls = clean_main.starts_with("http://") || clean_main.starts_with("https://");
            let primary_src = if is_hls {
                format!("ffmpeg:{clean_main}#video=h264#audio=aac")
            } else {
                clean_main.clone()
            };
            let transcode_main = format!("ffmpeg:{main_name}#video=h264#hardware");
            let transcode_main_sw = format!("ffmpeg:{main_name}#video=h264");
            let _ = client
                .put(format!("http://127.0.0.1:{}/api/streams", self.go2rtc_port))
                .query(&[
                    ("name", main_name.as_str()),
                    ("src", primary_src.as_str()),
                    ("src", transcode_main.as_str()),
                    ("src", transcode_main_sw.as_str()),
                ])
                .send()
                .await;
        }
        let sub_url = if cam.sub_rtsp.trim().is_empty() {
            cam.main_rtsp.trim()
        } else {
            cam.sub_rtsp.trim()
        };
        if !sub_url.is_empty() {
            let clean_sub = sanitize_rtsp_url(sub_url);
            let is_hls = clean_sub.starts_with("http://") || clean_sub.starts_with("https://");
            let primary_sub = if is_hls {
                format!("ffmpeg:{clean_sub}#video=h264#audio=aac")
            } else {
                clean_sub.clone()
            };
            let transcode_sub = format!("ffmpeg:{sub_name}#video=h264");
            let _ = client
                .put(format!("http://127.0.0.1:{}/api/streams", self.go2rtc_port))
                .query(&[
                    ("name", sub_name.as_str()),
                    ("src", primary_sub.as_str()),
                    ("src", transcode_sub.as_str()),
                ])
                .send()
                .await;
        }
        Ok(())
    }

    pub fn probe_rtsp(&self, rtsp_url: &str, use_tcp: bool) -> ProbeResult {
        let clean_url = sanitize_rtsp_url(rtsp_url);

        // Native DVRIP/NETIP URLs (`dvrip://...`) are streamed directly by go2rtc (not ffprobe)
        if clean_url.starts_with("dvrip://") {
            if let Ok(parsed) = url::Url::parse(&clean_url) {
                let host = parsed.host_str().unwrap_or("");
                let port = parsed.port().unwrap_or(34567);
                if !host.is_empty() && crate::drivers::probe_dvrip_port(host, port) {
                    return ProbeResult {
                        ok: true,
                        codec: "DVRIP/H264".to_string(),
                        width: 1920,
                        height: 1080,
                        fps: "25.0".to_string(),
                        bitrate_kbps: 0,
                        message: format!("Kết nối DVRIP/NETIP thành công ({host}:{port} qua go2rtc)"),
                    };
                }
            }
            return ProbeResult {
                ok: false,
                codec: String::new(),
                width: 0,
                height: 0,
                fps: String::new(),
                bitrate_kbps: 0,
                message: "Không kết nối được cổng DVRIP/NETIP 34567".to_string(),
            };
        }

        let Some(ffprobe) = self.resolve_binary("ffprobe.exe") else {
            return ProbeResult {
                ok: false,
                codec: String::new(),
                width: 0,
                height: 0,
                fps: String::new(),
                bitrate_kbps: 0,
                message: "Không tìm thấy ffprobe.exe".to_string(),
            };
        };

        let mut cmd = Command::new(ffprobe);
        cmd.args(["-v", "quiet", "-print_format", "json", "-show_streams", "-show_format"]);
        if use_tcp && clean_url.starts_with("rtsp://") {
            cmd.args(["-rtsp_transport", "tcp"]);
        }
        cmd.args(["-timeout", "5000000", clean_url.as_str()]);
        platform::apply_no_window(&mut cmd);

        match cmd.output() {
            Ok(out) if out.status.success() => {
                let text = String::from_utf8_lossy(&out.stdout);
                if let Ok(json) = serde_json::from_str::<serde_json::Value>(&text) {
                    let streams = json["streams"].as_array();
                    if let Some(v) = streams.and_then(|arr| {
                        arr.iter()
                            .find(|s| s["codec_type"].as_str() == Some("video"))
                    }) {
                        let codec = v["codec_name"].as_str().unwrap_or("h264").to_uppercase();
                        let width = v["width"].as_u64().unwrap_or(0) as u32;
                        let height = v["height"].as_u64().unwrap_or(0) as u32;
                        let fps_raw = v["avg_frame_rate"].as_str().unwrap_or("25/1");
                        let fps = parse_fps(fps_raw);
                        let br = json["format"]["bit_rate"]
                            .as_str()
                            .and_then(|s| s.parse::<u64>().ok())
                            .unwrap_or(0)
                            / 1000;
                        return ProbeResult {
                            ok: true,
                            codec,
                            width,
                            height,
                            fps,
                            bitrate_kbps: br as u32,
                            message: format!("Kết nối luồng thành công ({}x{})", width, height),
                        };
                    }
                }
                ProbeResult {
                    ok: false,
                    codec: String::new(),
                    width: 0,
                    height: 0,
                    fps: String::new(),
                    bitrate_kbps: 0,
                    message: "Không đọc được luồng video từ RTSP".to_string(),
                }
            }
            Ok(out) => ProbeResult {
                ok: false,
                codec: String::new(),
                width: 0,
                height: 0,
                fps: String::new(),
                bitrate_kbps: 0,
                message: format!(
                    "Kết nối RTSP thất bại: {}",
                    String::from_utf8_lossy(&out.stderr).chars().take(180).collect::<String>()
                ),
            },
            Err(e) => ProbeResult {
                ok: false,
                codec: String::new(),
                width: 0,
                height: 0,
                fps: String::new(),
                bitrate_kbps: 0,
                message: format!("Lỗi chạy ffprobe: {e}"),
            },
        }
    }

    pub fn capture_snapshot_base64(&self, rtsp_url: &str, use_tcp: bool, save_to: Option<&Path>) -> Result<String, String> {
        let ffmpeg = self
            .resolve_binary("ffmpeg.exe")
            .ok_or_else(|| "Không tìm thấy ffmpeg.exe".to_string())?;

        let tmp = save_to
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| self.app_data_dir.join(format!("snap_{}.jpg", uuid::Uuid::new_v4())));
        if let Some(parent) = tmp.parent() {
            let _ = std::fs::create_dir_all(parent);
        }

        let clean_url = sanitize_rtsp_url(rtsp_url);
        let mut cmd = Command::new(ffmpeg);
        cmd.arg("-y");
        if use_tcp && clean_url.starts_with("rtsp://") {
            cmd.args(["-rtsp_transport", "tcp"]);
        }
        cmd.args([
            "-i",
            clean_url.as_str(),
            "-frames:v",
            "1",
            "-q:v",
            "4",
            tmp.to_string_lossy().as_ref(),
        ]);
        platform::apply_no_window(&mut cmd);

        let out = cmd.output().map_err(|e| format!("Lỗi ffmpeg snapshot: {e}"))?;
        if !out.status.success() || !tmp.exists() {
            return Err("Không thể chụp khung hình từ camera".to_string());
        }
        let bytes = std::fs::read(&tmp).map_err(|e| e.to_string())?;
        if save_to.is_none() {
            let _ = std::fs::remove_file(&tmp);
        }
        let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
        Ok(format!("data:image/jpeg;base64,{b64}"))
    }

    pub fn get_recordings_dir(&self, cfg: &StorageConfig) -> PathBuf {
        let dir = if cfg.storage_path.trim().is_empty() {
            self.app_data_dir.join("recordings")
        } else {
            PathBuf::from(cfg.storage_path.trim())
        };
        let _ = std::fs::create_dir_all(&dir);
        dir
    }

    pub fn start_recording(&self, cam: &Camera, cfg: &StorageConfig) -> Result<String, String> {
        let mut map = self.recorders.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(existing) = map.get_mut(&cam.id) {
            if let Ok(None) = existing.try_wait() {
                return Ok("Đang ghi hình".to_string());
            }
        }
        let ffmpeg = self
            .resolve_binary("ffmpeg.exe")
            .ok_or_else(|| "Không tìm thấy ffmpeg.exe".to_string())?;

        let base_dir = self.get_recordings_dir(cfg).join(&cam.id);
        std::fs::create_dir_all(&base_dir).map_err(|e| e.to_string())?;

        let seg_sec = cfg.segment_minutes.max(1) * 60;
        let out_pattern = base_dir.join("%Y-%m-%d_%H-%M-%S.mp4");
        let rtsp = sanitize_rtsp_url(if cam.main_rtsp.trim().is_empty() {
            &cam.sub_rtsp
        } else {
            &cam.main_rtsp
        });

        let mut cmd = Command::new(ffmpeg);
        cmd.args(["-hide_banner", "-loglevel", "warning"]);
        if cam.use_tcp && rtsp.starts_with("rtsp://") {
            cmd.args(["-rtsp_transport", "tcp"]);
        }
        cmd.args([
            "-i",
            rtsp.as_str(),
            "-c:v",
            "copy",
            "-c:a",
            "aac",
            "-f",
            "segment",
            "-segment_time",
            &seg_sec.to_string(),
            "-segment_format",
            "mp4",
            "-segment_format_options",
            "movflags=+frag_keyframe+empty_moov+default_base_moof",
            "-reset_timestamps",
            "1",
            "-strftime",
            "1",
            out_pattern.to_string_lossy().as_ref(),
        ]);
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        platform::apply_no_window(&mut cmd);

        let child = cmd.spawn().map_err(|e| format!("Không thể bắt đầu ghi hình: {e}"))?;
        map.insert(cam.id.clone(), child);
        Ok(base_dir.to_string_lossy().to_string())
    }

    pub fn stop_recording(&self, cam_id: &str) {
        let mut map = self.recorders.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(mut child) = map.remove(cam_id) {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    pub fn is_camera_recording(&self, cam_id: &str) -> bool {
        let mut map = self.recorders.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(child) = map.get_mut(cam_id) {
            if let Ok(None) = child.try_wait() {
                return true;
            }
            map.remove(cam_id);
        }
        false
    }

    /// Starts a lightweight rolling Pre-Event Ring Buffer (`_pre_<cam_id>/ring_%02d.mp4`)
    /// so security events can preserve the last `pre_sec` seconds before an alert triggers.
    pub fn ensure_pre_event_ring(&self, cam: &Camera, pre_sec: u32) -> Result<(), String> {
        if pre_sec == 0 {
            return Ok(());
        }
        let ring_key = format!("_ring_{}", cam.id);
        let mut map = self.recorders.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(existing) = map.get_mut(&ring_key) {
            if let Ok(None) = existing.try_wait() {
                return Ok(());
            }
        }
        let Some(ffmpeg) = self.resolve_binary("ffmpeg.exe") else {
            return Ok(());
        };
        let ring_dir = self.app_data_dir.join("pre_buffer").join(&cam.id);
        let _ = std::fs::create_dir_all(&ring_dir);
        let wrap_count = ((pre_sec as f32) / 3.0).ceil().clamp(2.0, 20.0) as u32;
        let out_pattern = ring_dir.join("ring_%02d.mp4");
        let rtsp = sanitize_rtsp_url(if cam.sub_rtsp.trim().is_empty() {
            &cam.main_rtsp
        } else {
            &cam.sub_rtsp
        });
        if !rtsp.starts_with("rtsp://") {
            return Ok(());
        }
        let mut cmd = Command::new(ffmpeg);
        cmd.args(["-hide_banner", "-loglevel", "quiet"]);
        if cam.use_tcp {
            cmd.args(["-rtsp_transport", "tcp"]);
        }
        cmd.args([
            "-i",
            rtsp.as_str(),
            "-c:v",
            "copy",
            "-an",
            "-f",
            "segment",
            "-segment_time",
            "3",
            "-segment_wrap",
            &wrap_count.to_string(),
            "-segment_format",
            "mp4",
            "-segment_format_options",
            "movflags=+frag_keyframe+empty_moov+default_base_moof",
            "-reset_timestamps",
            "1",
            out_pattern.to_string_lossy().as_ref(),
        ]);
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        platform::apply_no_window(&mut cmd);
        if let Ok(child) = cmd.spawn() {
            map.insert(ring_key, child);
        }
        Ok(())
    }

    /// Saves the latest pre-event ring segment into recordings when a security event occurs.
    pub fn snapshot_pre_event_clip(&self, cam_id: &str, cfg: &StorageConfig) -> Option<String> {
        let ring_dir = self.app_data_dir.join("pre_buffer").join(cam_id);
        let entries = std::fs::read_dir(&ring_dir).ok()?;
        let mut files: Vec<(std::time::SystemTime, PathBuf)> = entries
            .flatten()
            .filter_map(|e| {
                let p = e.path();
                if p.extension().and_then(|s| s.to_str()) == Some("mp4") {
                    let m = e.metadata().ok()?;
                    if m.len() > 2048 {
                        return Some((m.modified().ok()?, p));
                    }
                }
                None
            })
            .collect();
        files.sort_by(|a, b| b.0.cmp(&a.0));
        let newest = files.first()?.1.clone();
        let dest_dir = self.get_recordings_dir(cfg).join(cam_id);
        let _ = std::fs::create_dir_all(&dest_dir);
        let dest = dest_dir.join(format!("preevent_{}.mp4", Local::now().format("%Y-%m-%d_%H-%M-%S")));
        std::fs::copy(&newest, &dest).ok()?;
        Some(dest.to_string_lossy().to_string())
    }

    pub fn active_recording_count(&self) -> usize {
        let mut map = self.recorders.lock().unwrap_or_else(|e| e.into_inner());
        map.retain(|_, c| matches!(c.try_wait(), Ok(None)));
        map.len()
    }

    pub fn scan_recording_files(&self, cfg: &StorageConfig, cameras: &[Camera]) -> Vec<RecordingSegment> {
        let root = self.get_recordings_dir(cfg);
        let cam_names: HashMap<String, String> = cameras
            .iter()
            .map(|c| (c.id.clone(), c.name.clone()))
            .collect();
        let mut segments = Vec::new();
        if let Ok(entries) = std::fs::read_dir(&root) {
            for entry in entries.flatten() {
                if !entry.path().is_dir() {
                    continue;
                }
                let cam_id = entry.file_name().to_string_lossy().to_string();
                let cam_name = cam_names
                    .get(&cam_id)
                    .cloned()
                    .unwrap_or_else(|| cam_id.clone());
                if let Ok(files) = std::fs::read_dir(entry.path()) {
                    for f in files.flatten() {
                        let p = f.path();
                        if p.extension().and_then(|s| s.to_str()) != Some("mp4") {
                            continue;
                        }
                        if let Ok(meta) = f.metadata() {
                            let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("");
                            let start_time = stem.replace('_', " ").replacen('-', ":", 0);
                            // Format YYYY-MM-DD_HH-MM-SS -> YYYY-MM-DD HH:MM:SS
                            let formatted = if stem.len() >= 19 {
                                format!(
                                    "{} {}:{}:{}",
                                    &stem[0..10],
                                    &stem[11..13],
                                    &stem[14..16],
                                    &stem[17..19]
                                )
                            } else {
                                start_time
                            };
                            let id = format!("{}_{}", cam_id, stem);
                            segments.push(RecordingSegment {
                                id,
                                camera_id: cam_id.clone(),
                                camera_name: cam_name.clone(),
                                file_path: p.to_string_lossy().to_string(),
                                start_time: formatted.clone(),
                                end_time: formatted,
                                duration_sec: cfg.segment_minutes * 60,
                                size_bytes: meta.len(),
                                rec_type: "24x7".to_string(),
                                locked: false,
                            });
                        }
                    }
                }
            }
        }
        segments
    }

    pub fn export_clip(
        &self,
        input_path: &str,
        start_sec: u32,
        end_sec: Option<u32>,
        privacy_blur: bool,
        cfg: &StorageConfig,
    ) -> Result<ExportClipResult, String> {
        let ffmpeg = self
            .resolve_binary("ffmpeg.exe")
            .ok_or_else(|| "Không tìm thấy ffmpeg.exe".to_string())?;
        let export_dir = self.get_recordings_dir(cfg).join("exports");
        std::fs::create_dir_all(&export_dir).map_err(|e| e.to_string())?;
        let ts = Local::now().format("%Y%m%d_%H%M%S");
        let out_path = export_dir.join(format!("evidence_{ts}.mp4"));

        let mut cmd = Command::new(ffmpeg);
        cmd.args(["-y", "-ss", &start_sec.to_string(), "-i", input_path]);
        if let Some(end) = end_sec {
            if end > start_sec {
                cmd.args(["-t", &(end - start_sec).to_string()]);
            }
        }
        if privacy_blur {
            cmd.args(["-vf", "boxblur=6:1", "-c:v", "libx264", "-preset", "veryfast", "-c:a", "aac"]);
        } else {
            cmd.args(["-c", "copy"]);
        }
        cmd.arg(out_path.to_string_lossy().as_ref());
        platform::apply_no_window(&mut cmd);

        let out = cmd.output().map_err(|e| format!("Lỗi xuất clip: {e}"))?;
        if !out.status.success() || !out_path.exists() {
            return Err("Xuất clip MP4 thất bại".to_string());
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

    pub fn cleanup_storage(&self, cfg: &StorageConfig) -> Result<u64, String> {
        let root = self.get_recordings_dir(cfg);
        let max_bytes = (cfg.max_storage_gb as u64) * 1024 * 1024 * 1024;
        let mut files: Vec<(PathBuf, u64, std::time::SystemTime)> = Vec::new();
        let mut total: u64 = 0;

        if let Ok(dirs) = std::fs::read_dir(&root) {
            for d in dirs.flatten() {
                if !d.path().is_dir() || d.file_name() == "exports" {
                    continue;
                }
                if let Ok(entries) = std::fs::read_dir(d.path()) {
                    for f in entries.flatten() {
                        if let Ok(meta) = f.metadata() {
                            if meta.is_file() {
                                let len = meta.len();
                                let mtime = meta.modified().unwrap_or(std::time::UNIX_EPOCH);
                                total += len;
                                files.push((f.path(), len, mtime));
                            }
                        }
                    }
                }
            }
        }

        files.sort_by_key(|f| f.2);
        let mut freed: u64 = 0;
        let cutoff = std::time::SystemTime::now()
            .checked_sub(std::time::Duration::from_secs(
                (cfg.retention_days as u64) * 86400,
            ))
            .unwrap_or(std::time::UNIX_EPOCH);

        for (path, len, mtime) in files {
            let over_quota = cfg.auto_overwrite && total > max_bytes;
            let expired = mtime < cutoff;
            if over_quota || expired {
                if std::fs::remove_file(&path).is_ok() {
                    total = total.saturating_sub(len);
                    freed += len;
                }
            }
        }
        Ok(freed)
    }

    pub fn storage_used_bytes(&self, cfg: &StorageConfig) -> u64 {
        let root = self.get_recordings_dir(cfg);
        fn dir_size(p: &Path) -> u64 {
            let mut sum = 0;
            if let Ok(entries) = std::fs::read_dir(p) {
                for e in entries.flatten() {
                    if let Ok(m) = e.metadata() {
                        if m.is_dir() {
                            sum += dir_size(&e.path());
                        } else {
                            sum += m.len();
                        }
                    }
                }
            }
            sum
        }
        dir_size(&root)
    }

    pub fn open_native_mpv(
        &self,
        stream_name: &str,
        title: &str,
        geometry: Option<&str>,
        borderless: bool,
    ) -> Result<u32, String> {
        let _ = self.start_go2rtc();
        let mpv_bin = self.resolve_binary("mpv.exe").ok_or_else(|| {
            "Chưa cài đặt Plugin Native GPU Player (mpv). Vui lòng vào tab Plugin để tải và cài đặt 1 chạm."
                .to_string()
        })?;

        let rtsp_url = format!("rtsp://127.0.0.1:{}/{}", self.go2rtc_rtsp_port, stream_name);
        let mut cmd = Command::new(&mpv_bin);
        cmd.args([
            "--hwdec=auto-safe",
            "--profile=low-latency",
            "--untimed",
            "--no-cache",
            "--demuxer-lavf-o=rtsp_transport=tcp",
            "--force-window=immediate",
            "--keep-open=no",
            "--mute=yes",
            &format!("--title={title}"),
        ]);
        if borderless {
            cmd.arg("--no-border");
            cmd.arg("--osc=no");
        } else {
            cmd.arg("--osc=yes");
        }
        if let Some(geo) = geometry {
            cmd.arg(format!("--geometry={geo}"));
        }
        cmd.arg(&rtsp_url)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        platform::apply_no_window(&mut cmd);

        let child = cmd
            .spawn()
            .map_err(|e| format!("Không thể khởi chạy trình phát Native GPU (mpv): {e}"))?;
        let pid = child.id();

        let mut players = self.mpv_players.lock().unwrap_or_else(|e| e.into_inner());
        // Prune already-exited native windows
        players.retain_mut(|c| matches!(c.try_wait(), Ok(None)));
        players.push(child);
        Ok(pid)
    }

    pub fn close_all_native_mpv(&self) -> usize {
        let mut players = self.mpv_players.lock().unwrap_or_else(|e| e.into_inner());
        let mut closed = 0usize;
        for mut c in players.drain(..) {
            if c.kill().is_ok() {
                closed += 1;
            }
            let _ = c.wait();
        }
        closed
    }

    pub fn shutdown(&self) {
        self.close_all_native_mpv();
        let mut recs = self.recorders.lock().unwrap_or_else(|e| e.into_inner());
        for (_, mut c) in recs.drain() {
            let _ = c.kill();
            let _ = c.wait();
        }
        let mut g = self.go2rtc_proc.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(mut c) = g.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

fn sanitize_rtsp_url(raw: &str) -> String {
    // Strip any legacy #video=copy suffix and percent-encode extra '@' inside password
    let base = raw.split('#').next().unwrap_or(raw).trim();
    for scheme in ["rtsp://", "dvrip://", "http://", "https://"] {
        if let Some(rest) = base.strip_prefix(scheme) {
            let split_idx = rest.find('/').or_else(|| rest.find('?')).unwrap_or(rest.len());
            let authority = &rest[..split_idx];
            let tail = &rest[split_idx..];
            if let Some(last_at) = authority.rfind('@') {
                let userinfo = &authority[..last_at];
                let hostport = &authority[last_at + 1..];
                let encoded_userinfo = userinfo.replace('@', "%40");
                return format!("{scheme}{encoded_userinfo}@{hostport}{tail}");
            }
        }
    }
    base.to_string()
}

fn pick_free_port(preferred: u16) -> Option<u16> {
    if TcpListener::bind(("127.0.0.1", preferred)).is_ok() {
        return Some(preferred);
    }
    TcpListener::bind("127.0.0.1:0")
        .ok()
        .and_then(|l| l.local_addr().ok())
        .map(|a| a.port())
}

fn parse_fps(raw: &str) -> String {
    if let Some((n, d)) = raw.split_once('/') {
        let num: f64 = n.parse().unwrap_or(25.0);
        let den: f64 = d.parse().unwrap_or(1.0);
        if den > 0.0 {
            return format!("{:.1}", num / den);
        }
    }
    raw.to_string()
}
