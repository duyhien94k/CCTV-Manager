import { invoke, convertFileSrc } from "@tauri-apps/api/core";
import type {
  AlertConfig,
  AppSettings,
  AutoProbeResult,
  BinaryStatus,
  Camera,
  CameraAiConfig,
  CloudAccountsStore,
  CloudDeviceItem,
  CloudQuotaStats,
  DiscoveredDevice,
  EditionBuildResult,
  EditionProfile,
  EMapFloor,
  ExportClipResult,
  ExternalDriverInfo,
  HandoverReportRequest,
  HardwareDiagnostics,
  IeCapabilities,
  LocalAiInferenceResult,
  LocalAiPluginStatus,
  McpConfig,
  NetworkInterfaceInfo,
  NvrDevice,
  ParkingConfig,
  ParkingSession,
  PingTestResult,
  PluginHealthResult,
  PoeSwitchDevice,
  PortScanReport,
  ProbeResult,
  PtzCommand,
  RecordingSegment,
  SadpActionOutcome,
  SadpActivateRequest,
  SadpBatchIpRequest,
  SadpDevice,
  SadpModifyNetworkRequest,
  ScheduleGrid,
  SdRecordingItem,
  SecurityEvent,
  StorageConfig,
  SubnetHostHit,
  SystemStats,
  UpdateInfo,
  VpnDiagnostics,
  WebAppConfig,
  WebAppStatus,
  WebhookConfig,
} from "./types";

export const isTauri = () =>
  typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export const toAssetUrl = (path: string) => {
  if (!path) return "";
  if (path.startsWith("data:") || path.startsWith("http")) return path;
  try {
    return isTauri() ? convertFileSrc(path) : path;
  } catch {
    return path;
  }
};

export const api = {
  checkForUpdate: () => invoke<UpdateInfo>("check_for_update"),
  downloadAndInstallUpdate: (info: UpdateInfo) =>
    invoke<string>("download_and_install_update", {
      assetUrl: info.asset_url,
      assetName: info.asset_name,
      sha256: info.sha256,
    }),
  getSystemStats: () => invoke<SystemStats>("get_system_stats"),
  getBinaryStatus: () => invoke<BinaryStatus>("get_binary_status"),
  ensureGo2rtc: () => invoke<number>("ensure_go2rtc"),

  listCameras: () => invoke<Camera[]>("list_cameras"),
  saveCamera: (camera: Camera) => invoke<Camera>("save_camera", { camera }),
  deleteCamera: (id: string) => invoke<void>("delete_camera", { id }),
  checkCamerasHealth: () => invoke<Camera[]>("check_cameras_health"),

  scanLanOnvif: (bindIp?: string | null) =>
    invoke<DiscoveredDevice[]>("scan_lan_onvif", { bindIp: bindIp || null }),
  listNetworkInterfaces: () =>
    invoke<NetworkInterfaceInfo[]>("list_network_interfaces"),
  diagnoseHardware: () => invoke<HardwareDiagnostics>("diagnose_hardware"),
  probeRtspStream: (rtspUrl: string, useTcp: boolean) =>
    invoke<ProbeResult>("probe_rtsp_stream", { rtspUrl, useTcp }),
  testTcpRoute: (host: string, port: number) =>
    invoke<boolean>("test_tcp_route", { host, port }),
  captureCameraSnapshot: (cameraId: string, useSub: boolean) =>
    invoke<string>("capture_camera_snapshot", { cameraId, useSub }),
  controlPtz: (cmd: PtzCommand) => invoke<string>("control_ptz", { cmd }),
  autoProbeCameraProtocol: (
    ip: string,
    rtspPort: number,
    httpPort: number,
    username: string,
    password: string,
    brandHint: string
  ) =>
    invoke<AutoProbeResult>("auto_probe_camera_protocol", {
      ip,
      rtspPort,
      httpPort,
      username,
      password,
      brandHint,
    }),
  getOsArchTag: () => invoke<string>("get_os_arch_tag"),
  listExternalDrivers: () => invoke<ExternalDriverInfo[]>("list_external_drivers"),
  installDriverPlugin: (pluginId: string, downloadBaseUrl?: string | null) =>
    invoke<string>("install_driver_plugin", {
      pluginId,
      downloadBaseUrl: downloadBaseUrl || null,
    }),
  openDriversFolder: () => invoke<string>("open_drivers_folder"),
  importExternalDriverManifest: (jsonContent: string) =>
    invoke<string>("import_external_driver_manifest", { jsonContent }),
  deleteExternalDriver: (id: string) => invoke<string>("delete_external_driver", { id }),
  testExternalDriver: (id: string) =>
    invoke<PluginHealthResult>("test_external_driver", { id }),
  testMediaTool: (tool: "go2rtc" | "ffmpeg" | "local_ai" | "mpv") =>
    invoke<PluginHealthResult>("test_media_tool", { tool }),
  openMediaBinFolder: () => invoke<string>("open_media_bin_folder"),
  installGo2rtcPlugin: () => invoke<string>("install_go2rtc_plugin"),
  installMpvPlugin: () => invoke<string>("install_mpv_plugin"),
  openNativeMpvPlayer: (cameraId: string, quality: "hd" | "sd" | string) =>
    invoke<string>("open_native_mpv_player", { cameraId, quality }),
  openNativeMpvWall: (cameraIds: string[], quality: "hd" | "sd" | string) =>
    invoke<string>("open_native_mpv_wall", { cameraIds, quality }),
  closeNativeMpvPlayers: () => invoke<string>("close_native_mpv_players"),
  uninstallMediaBin: (binaryName: string) =>
    invoke<string>("uninstall_media_bin", { binaryName }),

  listNvrs: () => invoke<NvrDevice[]>("list_nvrs"),
  saveNvrWithChannels: (nvr: NvrDevice) =>
    invoke<NvrDevice>("save_nvr_with_channels", { nvr }),
  deleteNvr: (id: string) => invoke<void>("delete_nvr", { id }),

  listPoeSwitches: () => invoke<PoeSwitchDevice[]>("list_poe_switches"),
  savePoeSwitch: (sw: PoeSwitchDevice) =>
    invoke<PoeSwitchDevice>("save_poe_switch", { sw }),
  deletePoeSwitch: (id: string) => invoke<void>("delete_poe_switch", { id }),
  checkPoeSwitchesHealth: () =>
    invoke<PoeSwitchDevice[]>("check_poe_switches_health"),
  rebootPoeSwitchPort: (switchId: string, portNo: number) =>
    invoke<string>("reboot_poe_switch_port", { switchId, portNo }),
  detectIeCapabilities: () =>
    invoke<IeCapabilities>("detect_ie_capabilities"),
  openUrlInIeMode: (url: string, mode?: "ie_com" | "edge_ie" | string) =>
    invoke<string>("open_url_in_ie_mode", { url, mode: mode || "ie_com" }),
  openIeSecurityOptions: () => invoke<string>("open_ie_security_options"),
  nvrQuickAction: (nvrId: string, action: "check" | "sync_time" | "reboot") =>
    invoke<string>("nvr_quick_action", { nvrId, action }),
  fieldScanCctvPorts: (host: string) =>
    invoke<PortScanReport>("field_scan_cctv_ports", { host }),
  fieldScanIpRange: (subnetPrefix: string, startOctet: number, endOctet: number) =>
    invoke<SubnetHostHit[]>("field_scan_ip_range", {
      subnetPrefix,
      startOctet,
      endOctet,
    }),
  fieldPingHost: (host: string, count: number) =>
    invoke<PingTestResult>("field_ping_host", { host, count }),
  fieldExportHandover: (req: HandoverReportRequest) =>
    invoke<string>("field_export_handover", { req }),
  sadpDiscoverDevices: (bindIp?: string | null) =>
    invoke<SadpDevice[]>("sadp_discover_devices", { bindIp: bindIp || null }),
  sadpModifyNetwork: (req: SadpModifyNetworkRequest) =>
    invoke<string>("sadp_modify_network", { req }),
  sadpBatchModifyIp: (req: SadpBatchIpRequest) =>
    invoke<SadpActionOutcome[]>("sadp_batch_modify_ip", { req }),
  sadpActivateDevice: (req: SadpActivateRequest) =>
    invoke<string>("sadp_activate_device", { req }),
  sadpExportResetXml: (
    mac: string,
    ip: string,
    serial: string,
    bindIp?: string | null
  ) =>
    invoke<string>("sadp_export_reset_xml", {
      mac,
      ip,
      serial,
      bindIp: bindIp || null,
    }),
  sadpExportCsv: (devices: SadpDevice[]) =>
    invoke<string>("sadp_export_csv", { devices }),

  getStorageConfig: () => invoke<StorageConfig>("get_storage_config"),
  saveStorageConfig: (config: StorageConfig) =>
    invoke<void>("save_storage_config", { config }),
  getStorageUsedBytes: () => invoke<number>("get_storage_used_bytes"),
  cleanupStorageNow: () => invoke<number>("cleanup_storage_now"),
  setCameraRecording: (cameraId: string, mode: string) =>
    invoke<string>("set_camera_recording", { cameraId, mode }),

  listRecordings: (datePrefix?: string, cameraId?: string, recType?: string) =>
    invoke<RecordingSegment[]>("list_recordings", {
      datePrefix: datePrefix || null,
      cameraId: cameraId || null,
      recType: recType || null,
    }),
  toggleRecordingLock: (id: string, locked: boolean) =>
    invoke<void>("toggle_recording_lock", { id, locked }),
  exportEvidenceClip: (
    filePath: string,
    startSec: number,
    endSec: number | null,
    privacyBlur: boolean
  ) =>
    invoke<ExportClipResult>("export_evidence_clip", {
      filePath,
      startSec,
      endSec,
      privacyBlur,
    }),
  listCameraSdRecordings: (cameraId: string | null, datePrefix: string) =>
    invoke<SdRecordingItem[]>("list_camera_sd_recordings", {
      cameraId: cameraId && cameraId !== "all" ? cameraId : null,
      datePrefix,
    }),
  prepareSdPlaybackStream: (
    cameraId: string,
    startTime: string,
    endTime: string,
    sourceProtocol: string,
    playbackUri: string
  ) =>
    invoke<string>("prepare_sd_playback_stream", {
      cameraId,
      startTime,
      endTime,
      sourceProtocol,
      playbackUri,
    }),
  exportSdClip: (
    cameraId: string,
    startTime: string,
    endTime: string,
    sourceProtocol: string,
    playbackUri: string
  ) =>
    invoke<ExportClipResult>("export_sd_clip", {
      cameraId,
      startTime,
      endTime,
      sourceProtocol,
      playbackUri,
    }),
  openFolderInExplorer: (kind: "recordings" | "sdk" | "data") =>
    invoke<string>("open_folder_in_explorer", { kind }),

  getSchedule: (cameraId: string) =>
    invoke<ScheduleGrid>("get_schedule", { cameraId }),
  saveSchedule: (grid: ScheduleGrid) => invoke<void>("save_schedule", { grid }),

  getCameraAiConfig: (cameraId: string) =>
    invoke<CameraAiConfig>("get_camera_ai_config", { cameraId }),
  saveCameraAiConfig: (cfg: CameraAiConfig) =>
    invoke<void>("save_camera_ai_config", { cfg }),

  listEvents: (
    query?: string,
    datePrefix?: string,
    cameraId?: string,
    eventType?: string
  ) =>
    invoke<SecurityEvent[]>("list_events", {
      query: query || null,
      datePrefix: datePrefix || null,
      cameraId: cameraId || null,
      eventType: eventType || null,
    }),
  recordSecurityEvent: (event: SecurityEvent) =>
    invoke<SecurityEvent>("record_security_event", { event }),
  setEventFeedback: (eventId: string, feedback: "true_positive" | "false_alarm" | "unverified") =>
    invoke<void>("set_event_feedback", { eventId, feedback }),
  openSpotMonitorWindow: (cameraId?: string | null) =>
    invoke<string>("open_spot_monitor_window", { cameraId: cameraId || null }),
  getLocalAiPluginStatus: () => invoke<LocalAiPluginStatus>("get_local_ai_plugin_status"),
  installLocalAiPlugin: () => invoke<LocalAiPluginStatus>("install_local_ai_plugin"),
  uninstallLocalAiPlugin: () => invoke<LocalAiPluginStatus>("uninstall_local_ai_plugin"),
  openLocalAiPluginFolder: () => invoke<string>("open_local_ai_plugin_folder"),
  runLocalAiInference: (cameraId: string, confidence: number) =>
    invoke<LocalAiInferenceResult>("run_local_ai_inference", { cameraId, confidence }),

  getAlertConfig: () => invoke<AlertConfig>("get_alert_config"),
  saveAlertConfig: (config: AlertConfig) =>
    invoke<void>("save_alert_config", { config }),
  verifyTelegram: (token: string) =>
    invoke<Record<string, unknown>>("verify_telegram", { token }),
  checkTelegramPair: (token: string, code: string) =>
    invoke<string | null>("check_telegram_pair", { token, code }),
  testTelegramSend: (token: string, chatId: string, text: string) =>
    invoke<string>("test_telegram_send", { token, chatId, text }),
  verifyGeminiKey: (apiKey: string) =>
    invoke<string>("verify_gemini_key", { apiKey }),
  analyzeCameraGemini: (cameraId: string, snapshotDataUrl?: string | null) =>
    invoke<SecurityEvent>("analyze_camera_gemini", {
      cameraId,
      snapshotDataUrl: snapshotDataUrl || null,
    }),

  getWebappConfig: () => invoke<WebAppConfig>("get_webapp_config"),
  getWebappStatus: () => invoke<WebAppStatus>("get_webapp_status"),
  saveAndApplyWebappConfig: (config: WebAppConfig) =>
    invoke<WebAppStatus>("save_and_apply_webapp_config", { config }),
  openUrlInBrowser: (url: string) => invoke<void>("open_url_in_browser", { url }),
  getMcpConfig: () => invoke<McpConfig>("get_mcp_config"),
  saveAndApplyMcpConfig: (config: McpConfig) =>
    invoke<boolean>("save_and_apply_mcp_config", { config }),
  diagnoseVpnStatus: () => invoke<VpnDiagnostics>("diagnose_vpn_status"),
  openWindowsVpnSettings: () => invoke<void>("open_windows_vpn_settings"),
  getCloudAccounts: () => invoke<CloudAccountsStore>("get_cloud_accounts"),
  saveCloudAccounts: (store: CloudAccountsStore) =>
    invoke<void>("save_cloud_accounts", { store }),
  connectImouOpenapi: (serverHost: string, appId: string, appSecret: string) =>
    invoke<string>("connect_imou_openapi", { serverHost, appId, appSecret }),
  syncImouDevices: (
    serverHost: string,
    appId: string,
    appSecret: string,
    accessToken: string
  ) =>
    invoke<CloudDeviceItem[]>("sync_imou_devices", {
      serverHost,
      appId,
      appSecret,
      accessToken,
    }),
  bindImouDevice: (
    serverHost: string,
    appId: string,
    appSecret: string,
    accessToken: string,
    deviceId: string,
    safetyCode: string
  ) =>
    invoke<string>("bind_imou_device", {
      serverHost,
      appId,
      appSecret,
      accessToken,
      deviceId,
      safetyCode,
    }),
  addImouCloudCamera: (
    serverHost: string,
    appId: string,
    appSecret: string,
    accessToken: string,
    deviceId: string,
    deviceName: string,
    deviceModel: string,
    brand: string
  ) =>
    invoke<Camera>("add_imou_cloud_camera", {
      serverHost,
      appId,
      appSecret,
      accessToken,
      deviceId,
      deviceName,
      deviceModel,
      brand,
    }),
  connectEzvizOpenapi: (serverHost: string, appKey: string, appSecret: string) =>
    invoke<[string, string]>("connect_ezviz_openapi", { serverHost, appKey, appSecret }),
  bindEzvizDevice: (
    serverHost: string,
    accessToken: string,
    deviceSerial: string,
    validateCode: string
  ) =>
    invoke<string>("bind_ezviz_device", {
      serverHost,
      accessToken,
      deviceSerial,
      validateCode,
    }),
  syncEzvizDevices: (serverHost: string, accessToken: string) =>
    invoke<CloudDeviceItem[]>("sync_ezviz_devices", { serverHost, accessToken }),
  addEzvizCloudCamera: (
    serverHost: string,
    accessToken: string,
    deviceSerial: string,
    deviceName: string,
    deviceModel: string,
    verifyCode: string
  ) =>
    invoke<Camera>("add_ezviz_cloud_camera", {
      serverHost,
      accessToken,
      deviceSerial,
      deviceName,
      deviceModel,
      verifyCode,
    }),
  connectHikOpenapi: (serverHost: string, appKey: string, secretKey: string) =>
    invoke<[string, string]>("connect_hik_openapi", { serverHost, appKey, secretKey }),
  syncHikDevices: (serverHost: string, accessToken: string) =>
    invoke<CloudDeviceItem[]>("sync_hik_devices", { serverHost, accessToken }),
  addHikCloudCamera: (
    serverHost: string,
    accessToken: string,
    deviceId: string,
    deviceName: string,
    deviceModel: string
  ) =>
    invoke<Camera>("add_hik_cloud_camera", {
      serverHost,
      accessToken,
      deviceId,
      deviceName,
      deviceModel,
    }),
  getCloudQuotaStats: () => invoke<CloudQuotaStats>("get_cloud_quota_stats"),
  clearCloudCaches: () => invoke<CloudQuotaStats>("clear_cloud_caches"),
  getWebhookConfig: () => invoke<WebhookConfig>("get_webhook_config"),
  saveWebhookConfig: (config: WebhookConfig) =>
    invoke<void>("save_webhook_config", { config }),
  simulateTestWebhook: (provider: string, msgId?: string | null) =>
    invoke<string>("simulate_test_webhook", { provider, msgId: msgId || null }),

  listEmaps: () => invoke<EMapFloor[]>("list_emaps"),
  saveEmap: (floor: EMapFloor) => invoke<EMapFloor>("save_emap", { floor }),
  deleteEmap: (id: string) => invoke<void>("delete_emap", { id }),

  getParkingConfig: () => invoke<ParkingConfig>("get_parking_config"),
  saveParkingConfig: (config: ParkingConfig) =>
    invoke<void>("save_parking_config", { config }),
  listParkingSessions: () => invoke<ParkingSession[]>("list_parking_sessions"),
  saveParkingSession: (session: ParkingSession) =>
    invoke<ParkingSession>("save_parking_session", { session }),

  getAppSettings: () => invoke<AppSettings>("get_app_settings"),
  saveAppSettings: (settings: AppSettings) =>
    invoke<void>("save_app_settings", { settings }),
  verifyAdminPin: (pin: string) => invoke<boolean>("verify_admin_pin", { pin }),
  verifyUserPin: (username: string, pin: string) =>
    invoke<boolean>("verify_user_pin", { username, pin }),
  hideToTray: () => invoke<void>("hide_to_tray"),
  exitAppNow: () => invoke<void>("exit_app_now"),
  getEditionProfile: () => invoke<EditionProfile>("get_edition_profile"),
  buildEditionPackage: (
    edition: "operator" | "manager" | "admin",
    lockEdition: boolean,
    includeCameras: boolean,
    createZip: boolean
  ) =>
    invoke<EditionBuildResult>("build_edition_package", {
      edition,
      lockEdition,
      includeCameras,
      createZip,
    }),
  dbIntegrityCheck: () => invoke<string>("db_integrity_check"),
  exportBackupJson: () => invoke<string>("export_backup_json"),
  importBackupJson: (jsonStr: string) =>
    invoke<string>("import_backup_json", { jsonStr }),
};
