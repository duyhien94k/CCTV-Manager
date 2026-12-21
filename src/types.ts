export type TabId =
  | "home"
  | "live"
  | "playback"
  | "cameras"
  | "recording"
  | "ai"
  | "alerts"
  | "mcp_vpn"
  | "emap"
  | "reports"
  | "plugins"
  | "docs"
  | "settings";

export type GridLayoutId = "1" | "4" | "1+5" | "1+7" | "9" | "1+12" | "16" | "25" | "35" | "64";

export interface Camera {
  id: string;
  name: string;
  brand: string;
  model: string;
  ip: string;
  port: number;
  onvif_port: number;
  username: string;
  password: string;
  main_rtsp: string;
  sub_rtsp: string;
  use_tcp: boolean;
  stream_profile: "main" | "sub" | string;
  group_name: string;
  nvr_id: string | null;
  channel: number;
  recording_mode: "off" | "24x7" | "motion" | "ai" | string;
  ai_enabled: boolean;
  status: "online" | "offline" | "unknown" | string;
  serial: string;
  mac: string;
  role: "normal" | "gate_in" | "gate_out" | string;
  ptz_supported?: boolean;
  onvif_pullpoint?: boolean;
  control_protocol?: string;
  created_at: string;
}

export interface NvrDevice {
  id: string;
  name: string;
  brand: string;
  host: string;
  http_port: number;
  rtsp_port: number;
  server_port: number;
  username: string;
  password: string;
  channel_count: number;
  use_tcp: boolean;
  status: string;
  created_at: string;
}

export interface PoeSwitchDevice {
  id: string;
  name: string;
  brand: string;
  model: string;
  ip: string;
  http_port: number;
  use_https: boolean;
  username: string;
  password: string;
  total_ports: number;
  poe_budget_w: number;
  location: string;
  status: "online" | "offline" | "unknown" | string;
  port_notes: Record<string, string>;
  created_at: string;
}

export interface IeCapabilities {
  os: string;
  has_ie: boolean;
  has_edge: boolean;
  recommended_mode: "ie_com" | "edge_ie" | "default" | string;
  note: string;
}

export interface PortCheckResult {
  port: number;
  service: string;
  open: boolean;
  latency_ms: number;
}

export interface PortScanReport {
  host: string;
  open_count: number;
  guessed_vendor: string;
  ports: PortCheckResult[];
}

export interface SubnetHostHit {
  ip: string;
  open_ports: number[];
  guessed_type: string;
  latency_ms: number;
}

export interface PingTestResult {
  host: string;
  sent: number;
  received: number;
  loss_percent: number;
  min_ms: number;
  avg_ms: number;
  max_ms: number;
  quality: string;
  method: string;
  samples: string[];
}

export interface HandoverChecklistItem {
  label: string;
  checked: boolean;
  note: string;
}

export interface HandoverReportRequest {
  site_name: string;
  customer_name: string;
  customer_phone: string;
  address: string;
  technician_name: string;
  technician_phone: string;
  warranty_months: number;
  notes: string;
  checklist: HandoverChecklistItem[];
}

export interface SadpDevice {
  id: string;
  protocol: "SADP" | "DHIP" | "ONVIF" | string;
  brand: string;
  model: string;
  device_type: string;
  ip: string;
  subnet_mask: string;
  gateway: string;
  mac: string;
  serial: string;
  firmware: string;
  http_port: number;
  command_port: number;
  rtsp_port: number;
  dhcp: boolean;
  activated: boolean;
  same_subnet: boolean;
  already_saved: boolean;
}

export interface SadpModifyNetworkRequest {
  protocol: string;
  brand: string;
  current_ip: string;
  mac: string;
  new_ip: string;
  subnet_mask: string;
  gateway: string;
  http_port: number;
  dhcp: boolean;
  username: string;
  password: string;
  bind_ip?: string | null;
}

export interface SadpBatchItem {
  protocol: string;
  brand: string;
  current_ip: string;
  mac: string;
  http_port: number;
  model: string;
}

export interface SadpBatchIpRequest {
  devices: SadpBatchItem[];
  start_ip: string;
  subnet_mask: string;
  gateway: string;
  dhcp: boolean;
  username: string;
  password: string;
  bind_ip?: string | null;
}

export interface SadpActionOutcome {
  mac: string;
  old_ip: string;
  new_ip: string;
  ok: boolean;
  message: string;
}

export interface SadpActivateRequest {
  protocol: string;
  ip: string;
  mac: string;
  http_port: number;
  new_password: string;
  bind_ip?: string | null;
}

export interface DiscoveredDevice {
  ip: string;
  onvif_port: number;
  rtsp_port: number;
  brand: string;
  model: string;
  serial: string;
  mac: string;
  xaddr: string;
  already_saved: boolean;
}

export interface DriveInfo {
  mount: string;
  total_gb: number;
  free_gb: number;
  used_gb: number;
}

export interface SystemStats {
  cpu_percent: number;
  ram_used_gb: number;
  ram_total_gb: number;
  disk_free_gb: number;
  drives: DriveInfo[];
  go2rtc_running: boolean;
  go2rtc_port: number;
  active_streams: number;
  active_recordings: number;
  camera_count: number;
  online_count: number;
  mcp_running: boolean;
  mcp_port: number;
}

export interface BinaryStatus {
  go2rtc_path: string | null;
  go2rtc_version?: string;
  ffmpeg_path: string | null;
  ffprobe_path: string | null;
  mpv_path?: string | null;
  mpv_version?: string;
  gpu_encoders?: string[];
  go2rtc_port: number;
  go2rtc_running: boolean;
  hikvision_sdk_ready: boolean;
  dahua_sdk_ready: boolean;
  sdk_dir: string;
}

export interface StorageConfig {
  storage_path: string;
  retention_days: number;
  max_storage_gb: number;
  segment_minutes: number;
  auto_overwrite: boolean;
}

export interface RecordingSegment {
  id: string;
  camera_id: string;
  camera_name: string;
  file_path: string;
  start_time: string;
  end_time: string;
  duration_sec: number;
  size_bytes: number;
  rec_type: string;
  locked: boolean;
}

export interface SecurityEvent {
  id: string;
  camera_id: string;
  camera_name: string;
  event_type: string;
  severity: string;
  confidence: number;
  summary: string;
  gemini_analysis: string;
  snapshot_path: string;
  plate_number: string;
  created_at: string;
  acknowledged: boolean;
  ai_feedback?: "unverified" | "true_positive" | "false_alarm" | string;
}

export interface RoiPoint {
  x: number;
  y: number;
}

export interface RoiShape {
  id: string;
  kind: "polygon" | "tripwire" | "privacy";
  label: string;
  points: RoiPoint[];
}

export interface CameraAiConfig {
  camera_id: string;
  enabled: boolean;
  detect_person: boolean;
  detect_vehicle: boolean;
  yolox_confidence: number;
  loitering_sec: number;
  max_fps: number;
  motion_sensitivity: number;
  detect_fall: boolean;
  fall_angle_sensitivity: number;
  fall_confirm_sec: number;
  detect_fire_smoke: boolean;
  fire_sensitivity: number;
  model_profile: string;
  sahi_enabled: boolean;
  ppe_enabled: boolean;
  face_enabled: boolean;
  shapes: RoiShape[];
}

export interface AlertConfig {
  gemini_api_key: string;
  gemini_tier_mode: string;
  gemini_daily_limit: number;
  gemini_per_cam_limit: number;
  gemini_concurrency: number;
  gemini_cooldown_sec: number;
  gemini_auto_new_cam: boolean;
  gemini_camera_ids: string[];
  gemini_today_used: number;
  telegram_bot_token: string;
  telegram_chat_id: string;
  telegram_clip_sec: number;
  telegram_urgent_repeat_sec: number;
  telegram_cooldown_sec: number;
  telegram_enabled: boolean;
  telegram_fallback_text: boolean;
  telegram_attach_media: boolean;
  quiet_hours_enabled: boolean;
  quiet_start: string;
  quiet_end: string;
  local_alarm_enabled?: boolean;
  local_alarm_siren?: boolean;
  local_alarm_tts?: boolean;
  local_alarm_spot_monitor?: boolean;
  local_alarm_camera_speaker?: boolean;
  local_alarm_message?: string;
}

export interface McpConfig {
  enabled: boolean;
  host: string;
  port: number;
  bearer_token: string;
  allow_status: boolean;
  allow_snapshot: boolean;
  allow_ptz: boolean;
}

export interface EMapPin {
  camera_id: string;
  x: number;
  y: number;
  angle: number;
  fov: number;
}

export interface EMapFloor {
  id: string;
  name: string;
  image_data: string;
  pins: EMapPin[];
}

export interface ParkingConfig {
  enabled: boolean;
  moto_day_vnd: number;
  moto_night_vnd: number;
  car_first_hour_vnd: number;
  car_next_hour_vnd: number;
}

export interface ParkingSession {
  id: string;
  plate: string;
  vehicle_type: "moto" | "car" | string;
  entry_time: string;
  exit_time: string | null;
  entry_cam: string;
  exit_cam: string | null;
  fee_vnd: number;
  status: "in" | "out" | string;
}

export interface ProbeResult {
  ok: boolean;
  codec: string;
  width: number;
  height: number;
  fps: string;
  bitrate_kbps: number;
  message: string;
}

export interface DetectedLens {
  channel: number;
  label: string;
  main_path: string;
  sub_path: string;
}

export interface AutoProbeResult {
  ok: boolean;
  detected_protocol: string;
  detected_brand: string;
  detected_model: string;
  main_url: string;
  sub_url: string;
  main_path: string;
  sub_path: string;
  rtsp_port: number;
  http_port: number;
  dvrip_supported: boolean;
  detected_lenses?: DetectedLens[];
  message: string;
}

export interface ExternalDriverInfo {
  id: string;
  name: string;
  version: string;
  brands: string[];
  executable: string;
  ready: boolean;
  description: string;
  license: string;
  manifest_path: string;
}

export interface PluginHealthResult {
  id: string;
  ok: boolean;
  sdk_ready: boolean;
  message: string;
}

export interface LocalAiPluginStatus {
  installed: boolean;
  plugin_dir: string;
  yolox_ready: boolean;
  yolox_size_mb: number;
  pose_ready: boolean;
  pose_size_mb: number;
  worker_ready: boolean;
  provider: string;
  version: string;
}

export interface LocalAiBox {
  label: string;
  confidence: number;
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface LocalAiInferenceResult {
  ok: boolean;
  provider: string;
  boxes: LocalAiBox[];
  fall_detected: boolean;
  elapsed_ms: number;
  summary: string;
}

export interface PtzCommand {
  camera_id: string;
  action: string;
  pan: number;
  tilt: number;
  zoom: number;
  speed: number;
  preset?: string;
}

export interface ExportClipResult {
  output_path: string;
  sha256: string;
  size_bytes: number;
}

export interface SdRecordingItem {
  id: string;
  camera_id: string;
  camera_name: string;
  channel: number;
  start_time: string;
  end_time: string;
  duration_sec: number;
  size_bytes: number;
  rec_type: "motion" | "alarm" | "24x7" | string;
  filename: string;
  source_protocol: string;
  playback_uri: string;
}

export interface WebhookConfig {
  enabled: boolean;
  secret: string;
  tunnel_url: string;
}

export interface WebhookEventLog {
  id: string;
  provider: string;
  device_id: string;
  event_type: string;
  summary: string;
  received_at: string;
}

export interface CloudQuotaStats {
  date: string;
  api_calls_today: number;
  cache_hits_today: number;
  token_refreshes_today: number;
  batch_calls_today: number;
  webhook_events_today: number;
  webhook_dedup_dropped: number;
  active_tokens: number;
  cached_hls_streams: number;
  cached_device_lists: number;
  last_webhook_at: string;
  recent_webhooks: WebhookEventLog[];
}

export interface EditionProfile {
  edition: "operator" | "manager" | "admin" | string;
  locked: boolean;
  label: string;
}

export interface EditionBuildResult {
  edition: string;
  output_dir: string;
  zip_path: string | null;
  size_mb: number;
  file_count: number;
  message: string;
}

export interface ScheduleGrid {
  camera_id: string;
  enabled: boolean;
  matrix: number[][];
}

export interface UserAccount {
  username: string;
  role: "admin" | "supervisor" | "operator" | string;
  pin: string;
  pin_set?: boolean;
}

export interface AppSettings {
  theme: "auto" | "light" | "dark" | string;
  eco_mode: boolean;
  global_ai_enabled: boolean;
  admin_pin: string;
  admin_pin_set?: boolean;
  custom_ffmpeg_path: string;
  custom_go2rtc_path: string;
  osd_show_name: boolean;
  osd_show_time: boolean;
  osd_show_status: boolean;
  osd_show_fullscreen: boolean;
  osd_font_size: number;
  osd_bg_opacity: number;
  performance_mode: string;
  shift_mode: string;
  auto_lock_minutes: number;
  ram_buffer_mb: number;
  cache_c_mb: number;
  keep_error_media_hours: number;
  pre_record_sec: number;
  close_action: "ask" | "minimize_tray" | "exit" | string;
  launch_at_startup: boolean;
  start_minimized: boolean;
  hevc_mode?: "gpu_transcode" | "native_mpv" | string;
  language?: "auto" | "vi" | "en" | string;
  users: UserAccount[];
}

export interface NetworkInterfaceInfo {
  name: string;
  ip: string;
  cidr: string;
}

export interface HardwareDiagnostics {
  cpu_brand: string;
  cpu_cores: number;
  ram_total_gb: number;
  ram_used_gb: number;
  gpus: string[];
  os_version: string;
  webview_hw_decode: string;
}

export interface CloudDeviceItem {
  device_id: string;
  name: string;
  model: string;
  status: string;
  channel_count: number;
}

export interface CloudAccountEntry {
  provider: "imou" | "hik_connect" | "dmss" | "ezviz" | "xiaomi" | string;
  region: string;
  auth_mode: string;
  account: string;
  secret: string;
  otp: string;
  prefer_tcp: boolean;
  connected: boolean;
  status_text: string;
  access_token: string;
  synced_devices: CloudDeviceItem[];
}

export interface RemoteSite {
  id: string;
  name: string;
  vpn_type: string;
  subnet: string;
}

export interface CloudAccountsStore {
  accounts: CloudAccountEntry[];
  sites: RemoteSite[];
}

export interface VpnDiagnostics {
  tailscale_installed: boolean;
  tailscale_running: boolean;
  tailscale_status: string;
  wireguard_active: boolean;
  wireguard_status: string;
  route_table_v4: string;
}

export interface WebAppConfig {
  enabled: boolean;
  port: number;
  pin: string;
  viewer_pin?: string;
  allow_ptz: boolean;
  pin_set?: boolean;
  viewer_pin_set?: boolean;
  clear_pin?: boolean;
  clear_viewer_pin?: boolean;
}

export interface WebAppStatus {
  running: boolean;
  port: number;
  urls: string[];
  lan_access?: boolean;
  auth_required?: boolean;
}

export interface UpdateInfo {
  current_version: string;
  latest_version: string;
  update_available: boolean;
  release_name: string;
  release_notes: string;
  release_url: string;
  asset_name: string | null;
  asset_url: string | null;
  asset_size: number | null;
  sha256: string | null;
}
