use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Camera {
    pub id: String,
    pub name: String,
    pub brand: String,
    pub model: String,
    pub ip: String,
    pub port: u16,
    pub onvif_port: u16,
    pub username: String,
    pub password: String,
    pub main_rtsp: String,
    pub sub_rtsp: String,
    pub use_tcp: bool,
    pub stream_profile: String, // "main" | "sub"
    pub group_name: String,
    pub nvr_id: Option<String>,
    pub channel: u16,
    pub recording_mode: String, // "off" | "24x7" | "motion" | "ai"
    pub ai_enabled: bool,
    pub status: String,         // "online" | "offline" | "unknown"
    pub serial: String,
    pub mac: String,
    pub role: String,           // "normal" | "gate_in" | "gate_out"
    #[serde(default = "default_true")]
    pub ptz_supported: bool,
    #[serde(default)]
    pub onvif_pullpoint: bool,
    #[serde(default = "default_auto_protocol")]
    pub control_protocol: String, // "auto" | "hikvision_isapi" | "dahua_cgi" | "hi3510_cgi" | "dvrip" | "onvif" | "plugin:<id>"
    pub created_at: String,
}

fn default_true() -> bool {
    true
}

fn default_auto_protocol() -> String {
    "auto".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NvrDevice {
    pub id: String,
    pub name: String,
    pub brand: String,
    pub host: String,
    pub http_port: u16,
    pub rtsp_port: u16,
    pub server_port: u16,
    pub username: String,
    pub password: String,
    pub channel_count: u16,
    pub use_tcp: bool,
    pub status: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveredDevice {
    pub ip: String,
    pub onvif_port: u16,
    pub rtsp_port: u16,
    pub brand: String,
    pub model: String,
    pub serial: String,
    pub mac: String,
    pub xaddr: String,
    pub already_saved: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DriveInfo {
    pub mount: String,
    pub total_gb: f64,
    pub free_gb: f64,
    pub used_gb: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemStats {
    pub cpu_percent: f32,
    pub ram_used_gb: f64,
    pub ram_total_gb: f64,
    pub disk_free_gb: f64,
    pub drives: Vec<DriveInfo>,
    pub go2rtc_running: bool,
    pub go2rtc_port: u16,
    pub active_streams: usize,
    pub active_recordings: usize,
    pub camera_count: usize,
    pub online_count: usize,
    pub mcp_running: bool,
    pub mcp_port: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BinaryStatus {
    pub go2rtc_path: Option<String>,
    #[serde(default)]
    pub go2rtc_version: String,
    pub ffmpeg_path: Option<String>,
    pub ffprobe_path: Option<String>,
    #[serde(default)]
    pub mpv_path: Option<String>,
    #[serde(default)]
    pub mpv_version: String,
    #[serde(default)]
    pub gpu_encoders: Vec<String>,
    pub go2rtc_port: u16,
    pub go2rtc_running: bool,
    pub hikvision_sdk_ready: bool,
    pub dahua_sdk_ready: bool,
    pub sdk_dir: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StorageConfig {
    pub storage_path: String,
    pub retention_days: u32,
    pub max_storage_gb: u32,
    pub segment_minutes: u32,
    pub auto_overwrite: bool,
}

impl Default for StorageConfig {
    fn default() -> Self {
        Self {
            storage_path: String::new(),
            retention_days: 14,
            max_storage_gb: 100,
            segment_minutes: 15,
            auto_overwrite: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecordingSegment {
    pub id: String,
    pub camera_id: String,
    pub camera_name: String,
    pub file_path: String,
    pub start_time: String,
    pub end_time: String,
    pub duration_sec: u32,
    pub size_bytes: u64,
    pub rec_type: String, // "24x7" | "motion" | "ai" | "manual"
    pub locked: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SecurityEvent {
    pub id: String,
    pub camera_id: String,
    pub camera_name: String,
    pub event_type: String, // "person" | "vehicle" | "fall" | "fire" | "tripwire" | "motion" | "lpr"
    pub severity: String,   // "info" | "warning" | "critical"
    pub confidence: f32,
    pub summary: String,
    pub gemini_analysis: String,
    pub snapshot_path: String,
    pub plate_number: String,
    pub created_at: String,
    pub acknowledged: bool,
    #[serde(default = "default_unverified")]
    pub ai_feedback: String, // "unverified" | "true_positive" | "false_alarm"
}

fn default_unverified() -> String {
    "unverified".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoiPoint {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoiShape {
    pub id: String,
    pub kind: String, // "polygon" | "tripwire" | "privacy"
    pub label: String,
    pub points: Vec<RoiPoint>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CameraAiConfig {
    pub camera_id: String,
    pub enabled: bool,
    pub detect_person: bool,
    pub detect_vehicle: bool,
    pub yolox_confidence: u32,
    pub loitering_sec: u32,
    pub max_fps: u32,
    pub motion_sensitivity: u32,
    pub detect_fall: bool,
    pub fall_angle_sensitivity: u32,
    pub fall_confirm_sec: u32,
    pub detect_fire_smoke: bool,
    pub fire_sensitivity: u32,
    pub model_profile: String,
    pub sahi_enabled: bool,
    pub ppe_enabled: bool,
    pub face_enabled: bool,
    pub shapes: Vec<RoiShape>,
}

impl Default for CameraAiConfig {
    fn default() -> Self {
        Self {
            camera_id: String::new(),
            enabled: false,
            detect_person: true,
            detect_vehicle: false,
            yolox_confidence: 55,
            loitering_sec: 20,
            max_fps: 2,
            motion_sensitivity: 55,
            detect_fall: false,
            fall_angle_sensitivity: 60,
            fall_confirm_sec: 4,
            detect_fire_smoke: false,
            fire_sensitivity: 60,
            model_profile: "yolox-nano".to_string(),
            sahi_enabled: false,
            ppe_enabled: false,
            face_enabled: false,
            shapes: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AlertConfig {
    pub gemini_api_key: String,
    pub gemini_tier_mode: String,
    pub gemini_daily_limit: u32,
    pub gemini_per_cam_limit: u32,
    pub gemini_concurrency: u32,
    pub gemini_cooldown_sec: u32,
    pub gemini_auto_new_cam: bool,
    pub gemini_camera_ids: Vec<String>,
    pub gemini_today_used: u32,
    pub telegram_bot_token: String,
    pub telegram_chat_id: String,
    pub telegram_clip_sec: u32,
    pub telegram_urgent_repeat_sec: u32,
    pub telegram_cooldown_sec: u32,
    pub telegram_enabled: bool,
    pub telegram_fallback_text: bool,
    pub telegram_attach_media: bool,
    pub quiet_hours_enabled: bool,
    pub quiet_start: String,
    pub quiet_end: String,
    #[serde(default)]
    pub local_alarm_enabled: bool,
    #[serde(default = "default_true")]
    pub local_alarm_siren: bool,
    #[serde(default = "default_true")]
    pub local_alarm_tts: bool,
    #[serde(default)]
    pub local_alarm_spot_monitor: bool,
    #[serde(default)]
    pub local_alarm_camera_speaker: bool,
    #[serde(default = "default_alarm_msg")]
    pub local_alarm_message: String,
}

fn default_alarm_msg() -> String {
    "Cảnh báo an ninh! Phát hiện xâm nhập trái phép tại khu vực giám sát.".to_string()
}

impl Default for AlertConfig {
    fn default() -> Self {
        Self {
            gemini_api_key: String::new(),
            gemini_tier_mode: "auto_flash_lite_to_flash".to_string(),
            gemini_daily_limit: 300,
            gemini_per_cam_limit: 45,
            gemini_concurrency: 2,
            gemini_cooldown_sec: 20,
            gemini_auto_new_cam: false,
            gemini_camera_ids: Vec::new(),
            gemini_today_used: 0,
            telegram_bot_token: String::new(),
            telegram_chat_id: String::new(),
            telegram_clip_sec: 15,
            telegram_urgent_repeat_sec: 0,
            telegram_cooldown_sec: 20,
            telegram_enabled: false,
            telegram_fallback_text: true,
            telegram_attach_media: true,
            quiet_hours_enabled: false,
            quiet_start: "23:00".to_string(),
            quiet_end: "06:00".to_string(),
            local_alarm_enabled: false,
            local_alarm_siren: true,
            local_alarm_tts: true,
            local_alarm_spot_monitor: false,
            local_alarm_camera_speaker: false,
            local_alarm_message: default_alarm_msg(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpConfig {
    pub enabled: bool,
    pub host: String,
    pub port: u16,
    pub bearer_token: String,
    pub allow_status: bool,
    pub allow_snapshot: bool,
    pub allow_ptz: bool,
}

impl Default for McpConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            host: "127.0.0.1".to_string(),
            port: 3840,
            bearer_token: format!(
                "cctv-{}{}",
                uuid::Uuid::new_v4().simple(),
                uuid::Uuid::new_v4().simple()
            ),
            allow_status: true,
            allow_snapshot: true,
            allow_ptz: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EMapPin {
    pub camera_id: String,
    pub x: f64, // 0..100 %
    pub y: f64, // 0..100 %
    pub angle: f64,
    pub fov: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EMapFloor {
    pub id: String,
    pub name: String,
    pub image_data: String, // data URL or file path
    pub pins: Vec<EMapPin>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParkingConfig {
    pub enabled: bool,
    pub moto_day_vnd: u32,
    pub moto_night_vnd: u32,
    pub car_first_hour_vnd: u32,
    pub car_next_hour_vnd: u32,
}

impl Default for ParkingConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            moto_day_vnd: 5000,
            moto_night_vnd: 10000,
            car_first_hour_vnd: 20000,
            car_next_hour_vnd: 15000,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParkingSession {
    pub id: String,
    pub plate: String,
    pub vehicle_type: String, // "moto" | "car"
    pub entry_time: String,
    pub exit_time: Option<String>,
    pub entry_cam: String,
    pub exit_cam: Option<String>,
    pub fee_vnd: u32,
    pub status: String, // "in" | "out"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProbeResult {
    pub ok: bool,
    pub codec: String,
    pub width: u32,
    pub height: u32,
    pub fps: String,
    pub bitrate_kbps: u32,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PtzCommand {
    pub camera_id: String,
    pub action: String, // "move" | "stop" | "zoom_in" | "zoom_out" | "home" | "goto_preset" | "set_preset"
    pub pan: f32,
    pub tilt: f32,
    pub zoom: f32,
    pub speed: f32,
    pub preset: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportClipResult {
    pub output_path: String,
    pub sha256: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScheduleGrid {
    pub camera_id: String,
    pub enabled: bool,
    // 7 days x 24 hours: 0=off, 1=24x7, 2=motion, 3=ai
    pub matrix: Vec<Vec<u8>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserAccount {
    pub username: String,
    pub role: String, // "admin" | "supervisor" | "operator"
    /// Stored PIN hash; redacted to "" when sent to the frontend.
    pub pin: String,
    #[serde(default)]
    pub pin_set: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    pub theme: String, // "light" | "dark"
    pub eco_mode: bool,
    pub global_ai_enabled: bool,
    /// Stored PIN hash; redacted to "" when sent to the frontend.
    pub admin_pin: String,
    #[serde(default)]
    pub admin_pin_set: bool,
    pub custom_ffmpeg_path: String,
    pub custom_go2rtc_path: String,
    pub osd_show_name: bool,
    pub osd_show_time: bool,
    pub osd_show_status: bool,
    #[serde(default = "default_true")]
    pub osd_show_fullscreen: bool,
    #[serde(default = "default_osd_font")]
    pub osd_font_size: u32,
    #[serde(default = "default_osd_opacity")]
    pub osd_bg_opacity: u32,
    #[serde(default = "default_perf_mode")]
    pub performance_mode: String,
    #[serde(default = "default_shift_mode")]
    pub shift_mode: String,
    #[serde(default)]
    pub auto_lock_minutes: u32,
    #[serde(default = "default_ram_buf")]
    pub ram_buffer_mb: u32,
    #[serde(default = "default_cache_mb")]
    pub cache_c_mb: u32,
    #[serde(default = "default_err_hrs")]
    pub keep_error_media_hours: u32,
    #[serde(default = "default_pre_rec")]
    pub pre_record_sec: u32,
    #[serde(default = "default_close_action")]
    pub close_action: String, // "ask" | "minimize_tray" | "exit"
    #[serde(default)]
    pub launch_at_startup: bool,
    #[serde(default)]
    pub start_minimized: bool,
    #[serde(default = "default_hevc_mode")]
    pub hevc_mode: String, // "gpu_transcode" (Hướng 1 mặc định) | "native_mpv" (Hướng 2 tùy chọn cho nhiều cam H.265 4K)
    #[serde(default = "default_language")]
    pub language: String, // "auto" (theo hệ thống) | "vi" | "en"
    #[serde(default)]
    pub users: Vec<UserAccount>,
}

fn default_osd_font() -> u32 { 13 }
fn default_osd_opacity() -> u32 { 65 }
fn default_perf_mode() -> String { "auto".to_string() }
fn default_shift_mode() -> String { "day_ai".to_string() }
fn default_ram_buf() -> u32 { 256 }
fn default_cache_mb() -> u32 { 1024 }
fn default_err_hrs() -> u32 { 24 }
fn default_pre_rec() -> u32 { 10 }
fn default_close_action() -> String { "ask".to_string() }
fn default_hevc_mode() -> String { "gpu_transcode".to_string() }
fn default_language() -> String { "auto".to_string() }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetworkInterfaceInfo {
    pub name: String,
    pub ip: String,
    pub cidr: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HardwareDiagnostics {
    pub cpu_brand: String,
    pub cpu_cores: usize,
    pub ram_total_gb: f64,
    pub ram_used_gb: f64,
    pub gpus: Vec<String>,
    pub os_version: String,
    pub webview_hw_decode: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CloudAccountEntry {
    pub provider: String, // "imou" | "hik_connect" | "dmss" | "ezviz" | "xiaomi"
    pub region: String,
    pub auth_mode: String,
    pub account: String,  // AppId or Email/Phone
    pub secret: String,   // AppSecret or Password
    pub otp: String,
    pub prefer_tcp: bool,
    pub connected: bool,
    pub status_text: String,
    pub access_token: String,
    pub synced_devices: Vec<CloudDeviceItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CloudDeviceItem {
    pub device_id: String,
    pub name: String,
    pub model: String,
    pub status: String,
    pub channel_count: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoteSite {
    pub id: String,
    pub name: String,
    pub vpn_type: String,
    pub subnet: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CloudAccountsStore {
    pub accounts: Vec<CloudAccountEntry>,
    pub sites: Vec<RemoteSite>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VpnDiagnostics {
    pub tailscale_installed: bool,
    pub tailscale_running: bool,
    pub tailscale_status: String,
    pub wireguard_active: bool,
    pub wireguard_status: String,
    pub route_table_v4: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebAppConfig {
    pub enabled: bool,
    pub port: u16,
    /// Stored PIN hash; redacted to "" when sent to the frontend.
    pub pin: String,
    #[serde(default)]
    pub viewer_pin: String,
    pub allow_ptz: bool,
    #[serde(default)]
    pub pin_set: bool,
    #[serde(default)]
    pub viewer_pin_set: bool,
    /// Frontend-only intent flags: remove the stored PIN on save.
    #[serde(default)]
    pub clear_pin: bool,
    #[serde(default)]
    pub clear_viewer_pin: bool,
}

impl WebAppConfig {
    /// A PIN is what authorizes exposing the Web App beyond this computer.
    /// Whitespace-only values do not count.
    pub fn has_pin(&self) -> bool {
        !self.pin.trim().is_empty() || !self.viewer_pin.trim().is_empty()
    }

    pub fn lan_access_allowed(&self) -> bool {
        self.has_pin()
    }
}

impl Default for WebAppConfig {
    fn default() -> Self {
        Self {
            // Secure by default: a fresh install must not open a LAN server
            // before the user explicitly enables it and sets a PIN.
            enabled: false,
            port: 8088,
            pin: String::new(),
            viewer_pin: String::new(),
            allow_ptz: true,
            pin_set: false,
            viewer_pin_set: false,
            clear_pin: false,
            clear_viewer_pin: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebAppStatus {
    pub running: bool,
    pub port: u16,
    pub urls: Vec<String>,
    #[serde(default)]
    pub lan_access: bool,
    #[serde(default)]
    pub auth_required: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DetectedLens {
    pub channel: u16,
    pub label: String,
    pub main_path: String,
    pub sub_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutoProbeResult {
    pub ok: bool,
    pub detected_protocol: String,
    pub detected_brand: String,
    pub detected_model: String,
    pub main_url: String,
    pub sub_url: String,
    pub main_path: String,
    pub sub_path: String,
    pub rtsp_port: u16,
    pub http_port: u16,
    pub dvrip_supported: bool,
    #[serde(default)]
    pub detected_lenses: Vec<DetectedLens>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExternalDriverInfo {
    pub id: String,
    pub name: String,
    pub version: String,
    pub brands: Vec<String>,
    pub executable: String,
    pub ready: bool,
    pub description: String,
    pub license: String,
    pub manifest_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginHealthResult {
    pub id: String,
    pub ok: bool,
    pub sdk_ready: bool,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SdRecordingItem {
    pub id: String,
    pub camera_id: String,
    pub camera_name: String,
    pub channel: u16,
    pub start_time: String,
    pub end_time: String,
    pub duration_sec: u32,
    pub size_bytes: u64,
    pub rec_type: String, // "motion" | "alarm" | "24x7"
    pub filename: String,
    pub source_protocol: String, // "dahua_sdk" | "dahua_cgi" | "hikvision_isapi"
    pub playback_uri: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebhookConfig {
    pub enabled: bool,
    pub secret: String,
    pub tunnel_url: String,
}

impl Default for WebhookConfig {
    fn default() -> Self {
        Self {
            // Off by default; receiving webhooks also requires a secret.
            enabled: false,
            secret: String::new(),
            tunnel_url: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebhookEventLog {
    pub id: String,
    pub provider: String,
    pub device_id: String,
    pub event_type: String,
    pub summary: String,
    pub received_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CloudQuotaStats {
    pub date: String,
    pub api_calls_today: u64,
    pub cache_hits_today: u64,
    pub token_refreshes_today: u64,
    pub batch_calls_today: u64,
    pub webhook_events_today: u64,
    pub webhook_dedup_dropped: u64,
    pub active_tokens: usize,
    pub cached_hls_streams: usize,
    pub cached_device_lists: usize,
    pub last_webhook_at: String,
    pub recent_webhooks: Vec<WebhookEventLog>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EditionProfile {
    pub edition: String, // "operator" | "manager" | "admin"
    pub locked: bool,
    pub label: String,
}

impl Default for EditionProfile {
    fn default() -> Self {
        Self {
            edition: "admin".to_string(),
            locked: false,
            label: "Administrator (Đầy đủ)".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EditionBuildResult {
    pub edition: String,
    pub output_dir: String,
    pub zip_path: Option<String>,
    pub size_mb: f64,
    pub file_count: usize,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PoeSwitchDevice {
    pub id: String,
    pub name: String,
    pub brand: String,
    pub model: String,
    pub ip: String,
    #[serde(default = "default_http_port")]
    pub http_port: u16,
    #[serde(default)]
    pub use_https: bool,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub password: String,
    #[serde(default = "default_poe_ports")]
    pub total_ports: u16,
    #[serde(default = "default_poe_budget")]
    pub poe_budget_w: u16,
    #[serde(default)]
    pub location: String,
    #[serde(default = "default_unknown")]
    pub status: String,
    #[serde(default)]
    pub port_notes: std::collections::HashMap<String, String>,
    #[serde(default)]
    pub snmp_community: String,
    #[serde(default = "default_snmp_port")]
    pub snmp_port: u16,
    #[serde(default)]
    pub created_at: String,
}

fn default_http_port() -> u16 {
    80
}
fn default_snmp_port() -> u16 {
    161
}
fn default_poe_ports() -> u16 {
    8
}
fn default_poe_budget() -> u16 {
    120
}
fn default_unknown() -> String {
    "unknown".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PoeWatchdogRule {
    pub id: String,
    #[serde(default = "default_true_flag")]
    pub enabled: bool,
    pub switch_id: String,
    pub switch_port: u16,
    pub target_ip: String,
    #[serde(default = "default_wd_threshold")]
    pub fail_threshold: u32,
    #[serde(default = "default_wd_cooldown")]
    pub cooldown_sec: u64,
    #[serde(default = "default_wd_max_per_hr")]
    pub max_reboots_per_hour: u32,
}

fn default_true_flag() -> bool {
    true
}
fn default_wd_threshold() -> u32 {
    3
}
fn default_wd_cooldown() -> u64 {
    600
}
fn default_wd_max_per_hr() -> u32 {
    3
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TopologyLink {
    pub camera_id: String,
    #[serde(default)]
    pub switch_id: String,
    #[serde(default)]
    pub switch_port: u16,
    #[serde(default)]
    pub nvr_id: String,
    #[serde(default)]
    pub nvr_channel: u16,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConfigSnapshot {
    pub id: String,
    pub ts: String,
    pub kind: String,
    pub target_id: String,
    pub target_host: String,
    #[serde(default)]
    pub channel: u16,
    pub prev_value: serde_json::Value,
    #[serde(default)]
    pub summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalAiPluginStatus {
    pub installed: bool,
    pub plugin_dir: String,
    pub yolox_ready: bool,
    pub yolox_size_mb: f64,
    pub pose_ready: bool,
    pub pose_size_mb: f64,
    pub worker_ready: bool,
    pub provider: String,
    pub version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalAiBox {
    pub label: String,
    pub confidence: f32,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalAiInferenceResult {
    pub ok: bool,
    pub provider: String,
    pub boxes: Vec<LocalAiBox>,
    pub fall_detected: bool,
    pub elapsed_ms: u64,
    pub summary: String,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: "auto".to_string(),
            eco_mode: false,
            global_ai_enabled: true,
            admin_pin: String::new(),
            admin_pin_set: false,
            custom_ffmpeg_path: String::new(),
            custom_go2rtc_path: String::new(),
            osd_show_name: true,
            osd_show_time: true,
            osd_show_status: true,
            osd_show_fullscreen: true,
            osd_font_size: 13,
            osd_bg_opacity: 65,
            performance_mode: "auto".to_string(),
            shift_mode: "day_ai".to_string(),
            auto_lock_minutes: 0,
            ram_buffer_mb: 256,
            cache_c_mb: 1024,
            keep_error_media_hours: 24,
            pre_record_sec: 10,
            close_action: "ask".to_string(),
            launch_at_startup: false,
            start_minimized: false,
            hevc_mode: "gpu_transcode".to_string(),
            language: "auto".to_string(),
            users: Vec::new(),
        }
    }
}
