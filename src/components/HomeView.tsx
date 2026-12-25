import React, { useEffect, useMemo, useState } from "react";
import {
  BookOpen,
  Calendar,
  Camera as CameraIcon,
  CheckCircle2,
  Clock,
  Cpu,
  ExternalLink,
  Globe,
  HardDrive,
  LayoutGrid,
  Network,
  Pencil,
  Play,
  Plus,
  Power,
  Radar,
  RefreshCw,
  RotateCcw,
  Search,
  Server,
  Settings,
  ShieldCheck,
  Trash2,
  Users,
  Wrench,
  X,
  Zap,
} from "lucide-react";
import {
  FluentAiQueryIcon,
  FluentAiRoiIcon,
  FluentBroadcastIcon,
  FluentCameraConfigIcon,
  FluentCloudNvrIcon,
  FluentDocsBookIcon,
  FluentEMapIcon,
  FluentEventCenterIcon,
  FluentFieldToolsIcon,
  FluentLiveCamIcon,
  FluentMcpVpnIcon,
  FluentNvrDeviceIcon,
  FluentPlaybackIcon,
  FluentPoeSwitchIcon,
  FluentRecordIcon,
  FluentReportIcon,
  FluentRoleLockIcon,
  FluentSadpToolIcon,
  FluentSirenAlertIcon,
  FluentSpotMonitorIcon,
  FluentTelegramGeminiIcon,
  FluentVideoWallIcon,
} from "./FluentIcons";
import { api } from "../api";
import { FieldToolsModal } from "./FieldToolsModal";
import { SadpToolsModal } from "./SadpToolsModal";
import type { RoleCapabilities } from "../utils/permissions";
import { useI18n } from "../utils/i18n";
import type {
  Camera,
  GridLayoutId,
  IeCapabilities,
  NvrDevice,
  PoeSwitchDevice,
  SystemStats,
  TabId,
} from "../types";

interface HomeViewProps {
  stats: SystemStats | null;
  cameras: Camera[];
  nvrs: NvrDevice[];
  roleCaps: RoleCapabilities;
  aiEnabled: boolean;
  onNavigate: (tab: TabId) => void;
  onOpenLive35: (layout?: GridLayoutId) => void;
  onRefresh: () => void;
  onNotify: (msg: string) => void;
  onOpenBroadcast: () => void;
  onOpenRoleModal: () => void;
  onOpenSettings: () => void;
  onQuickScanLan: () => void;
}

interface AppTile {
  label: string;
  icon: React.ReactNode;
  onClick: () => void;
  badge?: string;
}

type InfraTab = "cameras" | "nvrs" | "poe";

const POE_BRANDS = [
  "Hikvision",
  "Dahua",
  "KBVision",
  "TP-Link / Omada",
  "Ruijie / Reyee",
  "Ubiquiti UniFi",
  "MikroTik",
  "Cisco / Aruba",
  "Tenda / Unmanaged PoE",
];

const NVR_BRANDS = [
  "Hikvision",
  "Dahua",
  "KBVision",
  "IMOU",
  "EZVIZ",
  "XMeye",
  "Tiandy",
  "UNV",
  "ONVIF",
];

const EMPTY_POE_SWITCH: PoeSwitchDevice = {
  id: "",
  name: "",
  brand: "Hikvision",
  model: "",
  ip: "192.168.1.250",
  http_port: 80,
  use_https: false,
  username: "admin",
  password: "",
  total_ports: 8,
  poe_budget_w: 120,
  location: "",
  status: "unknown",
  port_notes: {},
  created_at: "",
};

const EMPTY_NVR: NvrDevice = {
  id: "",
  name: "",
  brand: "Hikvision",
  host: "192.168.1.200",
  http_port: 80,
  rtsp_port: 554,
  server_port: 8000,
  username: "admin",
  password: "",
  channel_count: 8,
  use_tcp: true,
  status: "unknown",
  created_at: "",
};

export const HomeView: React.FC<HomeViewProps> = ({
  stats,
  cameras,
  nvrs,
  roleCaps,
  aiEnabled,
  onNavigate,
  onOpenLive35,
  onRefresh,
  onNotify,
  onOpenBroadcast,
  onOpenRoleModal,
  onOpenSettings,
  onQuickScanLan,
}) => {
  const { t } = useI18n();
  // Infrastructure Hub modal (opened from icons in "Giám sát & Kiểm soát")
  const [infraOpen, setInfraOpen] = useState(false);
  const [fieldToolsOpen, setFieldToolsOpen] = useState(false);
  const [sadpOpen, setSadpOpen] = useState(false);
  const [infraTab, setInfraTab] = useState<InfraTab>("cameras");
  const [searchText, setSearchText] = useState("");
  const [switches, setSwitches] = useState<PoeSwitchDevice[]>([]);
  const [checkingHealth, setCheckingHealth] = useState(false);
  const [nvrBusyId, setNvrBusyId] = useState<string | null>(null);

  // Legacy IE / ActiveX support state
  const [ieCaps, setIeCaps] = useState<IeCapabilities | null>(null);
  const [ieMode, setIeMode] = useState<"ie_com" | "edge_ie">("ie_com");

  // Sub-modals inside Infrastructure Hub
  const [editingCam, setEditingCam] = useState<Camera | null>(null);
  const [editingNvr, setEditingNvr] = useState<NvrDevice | null>(null);
  const [editingSwitch, setEditingSwitch] = useState<PoeSwitchDevice | null>(null);
  const [portDialog, setPortDialog] = useState<{
    sw: PoeSwitchDevice;
    portNo: number;
    note: string;
    selectedCamId: string;
    rebooting: boolean;
  } | null>(null);
  const [saving, setSaving] = useState(false);

  const loadSwitches = async () => {
    try {
      const list = await api.listPoeSwitches();
      setSwitches(list);
    } catch {
      // ignore in browser preview
    }
  };

  useEffect(() => {
    loadSwitches();
    api
      .detectIeCapabilities()
      .then((caps) => {
        setIeCaps(caps);
        if (caps.recommended_mode === "edge_ie") setIeMode("edge_ie");
        else setIeMode("ie_com");
      })
      .catch(() => {});
  }, []);

  const openInfraModal = (tab: InfraTab) => {
    setInfraTab(tab);
    setInfraOpen(true);
    loadSwitches();
  };

  const filteredCameras = useMemo(() => {
    const q = searchText.trim().toLowerCase();
    if (!q) return cameras;
    return cameras.filter(
      (c) =>
        c.name.toLowerCase().includes(q) ||
        c.ip.toLowerCase().includes(q) ||
        c.brand.toLowerCase().includes(q) ||
        c.model.toLowerCase().includes(q) ||
        c.group_name.toLowerCase().includes(q)
    );
  }, [cameras, searchText]);

  const filteredNvrs = useMemo(() => {
    const q = searchText.trim().toLowerCase();
    if (!q) return nvrs;
    return nvrs.filter(
      (n) =>
        n.name.toLowerCase().includes(q) ||
        n.host.toLowerCase().includes(q) ||
        n.brand.toLowerCase().includes(q)
    );
  }, [nvrs, searchText]);

  const filteredSwitches = useMemo(() => {
    const q = searchText.trim().toLowerCase();
    if (!q) return switches;
    return switches.filter(
      (s) =>
        s.name.toLowerCase().includes(q) ||
        s.ip.toLowerCase().includes(q) ||
        s.brand.toLowerCase().includes(q) ||
        s.model.toLowerCase().includes(q) ||
        s.location.toLowerCase().includes(q)
    );
  }, [switches, searchText]);

  const openWebUrl = async (url: string, label: string) => {
    try {
      await api.openUrlInBrowser(url);
      onNotify(`Đang mở Web cấu hình của ${label}: ${url}`);
    } catch (e) {
      onNotify(`Không mở được trình duyệt (${url}): ${e}`);
    }
  };

  const openWebInIe = async (url: string, label: string) => {
    try {
      const msg = await api.openUrlInIeMode(url, ieMode);
      onNotify(`[${label}] ${msg}`);
    } catch (e) {
      onNotify(`Lỗi mở IE cho ${label}: ${e}`);
    }
  };

  const handleOpenIeOptions = async () => {
    try {
      const msg = await api.openIeSecurityOptions();
      onNotify(msg);
    } catch (e) {
      onNotify(`${e}`);
    }
  };

  const handleToggleCamProfile = async (cam: Camera) => {
    if (!roleCaps.canManageDevices) {
      onNotify("Chỉ tài khoản Administrator mới có quyền thay đổi cấu hình thiết bị.");
      return;
    }
    const nextProfile = cam.stream_profile === "main" ? "sub" : "main";
    try {
      await api.saveCamera({ ...cam, stream_profile: nextProfile });
      onRefresh();
      onNotify(
        `Đã chuyển ${cam.name} sang luồng ${nextProfile === "main" ? "HD (Main)" : "SD (Sub)"}`
      );
    } catch (e) {
      onNotify(`Lỗi đổi luồng: ${e}`);
    }
  };

  const handleSaveQuickCam = async () => {
    if (!editingCam) return;
    if (!editingCam.name.trim() || !editingCam.ip.trim()) {
      onNotify("Vui lòng nhập Tên và IP camera.");
      return;
    }
    setSaving(true);
    try {
      await api.saveCamera(editingCam);
      setEditingCam(null);
      onRefresh();
      onNotify(`Đã lưu cấu hình camera "${editingCam.name}"`);
    } catch (e) {
      onNotify(`Lỗi lưu camera: ${e}`);
    } finally {
      setSaving(false);
    }
  };

  const handleDeleteCamera = async (cam: Camera) => {
    if (!window.confirm(`Xóa camera "${cam.name}" (${cam.ip})?`)) return;
    try {
      await api.deleteCamera(cam.id);
      onRefresh();
      onNotify(`Đã xóa camera "${cam.name}"`);
    } catch (e) {
      onNotify(`Lỗi xóa camera: ${e}`);
    }
  };

  const handleSaveNvr = async () => {
    if (!editingNvr) return;
    if (!editingNvr.name.trim() || !editingNvr.host.trim()) {
      onNotify("Vui lòng nhập Tên và địa chỉ IP/Host của đầu thu.");
      return;
    }
    setSaving(true);
    try {
      await api.saveNvrWithChannels(editingNvr);
      setEditingNvr(null);
      onRefresh();
      onNotify(`Đã lưu đầu thu "${editingNvr.name}" và đồng bộ các kênh!`);
    } catch (e) {
      onNotify(`Lỗi lưu đầu thu: ${e}`);
    } finally {
      setSaving(false);
    }
  };

  const handleDeleteNvr = async (nvr: NvrDevice) => {
    if (!window.confirm(`Xóa đầu thu "${nvr.name}" (${nvr.host})?`)) return;
    try {
      await api.deleteNvr(nvr.id);
      onRefresh();
      onNotify(`Đã xóa đầu thu "${nvr.name}"`);
    } catch (e) {
      onNotify(`Lỗi xóa đầu thu: ${e}`);
    }
  };

  const handleNvrAction = async (nvr: NvrDevice, action: "check" | "sync_time" | "reboot") => {
    if (action === "reboot") {
      if (
        !window.confirm(
          `Khởi động lại đầu thu "${nvr.name}" (${nvr.host})?\nTất cả kênh trên đầu thu sẽ tạm gián đoạn 1–2 phút.`
        )
      ) {
        return;
      }
    }
    setNvrBusyId(`${nvr.id}_${action}`);
    try {
      const msg = await api.nvrQuickAction(nvr.id, action);
      onNotify(msg);
      if (action === "check") onRefresh();
    } catch (e) {
      onNotify(`${e}`);
    } finally {
      setNvrBusyId(null);
    }
  };

  const handleSaveSwitch = async () => {
    if (!editingSwitch) return;
    if (!editingSwitch.name.trim() || !editingSwitch.ip.trim()) {
      onNotify("Vui lòng nhập Tên và địa chỉ IP của Switch PoE.");
      return;
    }
    setSaving(true);
    try {
      const saved = await api.savePoeSwitch(editingSwitch);
      await loadSwitches();
      setEditingSwitch(null);
      onNotify(
        `Đã lưu Switch PoE "${saved.name}" (${saved.ip}) — ${
          saved.status === "online" ? "Online" : "Offline"
        }`
      );
    } catch (e) {
      onNotify(`Lỗi lưu Switch PoE: ${e}`);
    } finally {
      setSaving(false);
    }
  };

  const handleDeleteSwitch = async (sw: PoeSwitchDevice) => {
    if (!window.confirm(`Xóa Switch PoE "${sw.name}" (${sw.ip})?`)) return;
    try {
      await api.deletePoeSwitch(sw.id);
      await loadSwitches();
      onNotify(`Đã xóa Switch PoE "${sw.name}"`);
    } catch (e) {
      onNotify(`Lỗi xóa Switch PoE: ${e}`);
    }
  };

  const handleCheckInfraHealth = async () => {
    setCheckingHealth(true);
    try {
      if (infraTab === "poe") {
        const res = await api.checkPoeSwitchesHealth();
        setSwitches(res);
        const okCount = res.filter((s) => s.status === "online").length;
        onNotify(`Kiểm tra Switch PoE xong: ${okCount}/${res.length} Online`);
      } else {
        const res = await api.checkCamerasHealth();
        onRefresh();
        const okCount = res.filter((c) => c.status === "online").length;
        onNotify(`Kiểm tra Camera xong: ${okCount}/${res.length} Online`);
      }
    } catch (e) {
      onNotify(`Lỗi kiểm tra kết nối: ${e}`);
    } finally {
      setCheckingHealth(false);
    }
  };

  const handleSavePortNote = async () => {
    if (!portDialog) return;
    setSaving(true);
    try {
      const nextNotes = { ...(portDialog.sw.port_notes || {}) };
      const key = String(portDialog.portNo);
      if (portDialog.note.trim()) {
        nextNotes[key] = portDialog.note.trim();
      } else {
        delete nextNotes[key];
      }
      await api.savePoeSwitch({ ...portDialog.sw, port_notes: nextNotes });
      await loadSwitches();
      setPortDialog(null);
      onNotify(`Đã cập nhật ghi chú cổng P${portDialog.portNo} trên ${portDialog.sw.name}`);
    } catch (e) {
      onNotify(`Lỗi lưu cổng PoE: ${e}`);
    } finally {
      setSaving(false);
    }
  };

  const handleRebootPort = async () => {
    if (!portDialog) return;
    if (
      !window.confirm(
        `Khởi động lại nguồn PoE cổng P${portDialog.portNo} trên "${portDialog.sw.name}"?\nCamera gắn cổng này sẽ mất nguồn 5–10 giây để reboot.`
      )
    ) {
      return;
    }
    setPortDialog({ ...portDialog, rebooting: true });
    try {
      const msg = await api.rebootPoeSwitchPort(portDialog.sw.id, portDialog.portNo);
      onNotify(msg);
      setPortDialog(null);
    } catch (e) {
      onNotify(`${e}`);
      setPortDialog((prev) => (prev ? { ...prev, rebooting: false } : null));
    }
  };

  const bestLiveLayout: GridLayoutId =
    cameras.length <= 1
      ? "1"
      : cameras.length <= 4
      ? "4"
      : cameras.length <= 6
      ? "1+5"
      : cameras.length <= 8
      ? "1+7"
      : cameras.length <= 9
      ? "9"
      : cameras.length <= 13
      ? "1+12"
      : cameras.length <= 16
      ? "16"
      : cameras.length <= 25
      ? "25"
      : cameras.length <= 35
      ? "35"
      : "64";

  const videoApps: AppTile[] = [
    { label: t("home.tile.live", "Xem trực tiếp"), icon: <FluentLiveCamIcon />, onClick: () => onOpenLive35(bestLiveLayout) },
    { label: t("home.tile.playback", "Xem lại"), icon: <FluentPlaybackIcon />, onClick: () => onNavigate("playback") },
    { label: t("home.tile.ai_query", "Truy vấn AI"), icon: <FluentAiQueryIcon />, onClick: () => onNavigate("playback") },
    { label: t("home.tile.video_wall", "Video Wall"), icon: <FluentVideoWallIcon />, onClick: () => onOpenLive35(bestLiveLayout) },
    { label: t("home.tile.spot", "Màn hình Spot"), icon: <FluentSpotMonitorIcon />, onClick: () => onOpenLive35(cameras.length <= 1 ? "1" : "4") },
    { label: t("home.tile.record247", "Ghi hình & 24/7"), icon: <FluentRecordIcon />, onClick: () => onNavigate("recording") },
  ];

  // Camera · Đầu thu NVR/DVR · Switch PoE icons placed cleanly inside "Giám sát & Kiểm soát"
  const controlApps: AppTile[] = [
    {
      label: t("home.tile.cam_mgr", "Quản lý Camera"),
      icon: <FluentCameraConfigIcon />,
      badge: cameras.length > 0 ? String(cameras.length) : undefined,
      onClick: () => openInfraModal("cameras"),
    },
    {
      label: t("home.tile.nvr", "Đầu thu NVR/DVR"),
      icon: <FluentNvrDeviceIcon />,
      badge: nvrs.length > 0 ? String(nvrs.length) : undefined,
      onClick: () => openInfraModal("nvrs"),
    },
    {
      label: t("home.tile.poe", "Switch PoE"),
      icon: <FluentPoeSwitchIcon />,
      badge: switches.length > 0 ? String(switches.length) : undefined,
      onClick: () => openInfraModal("poe"),
    },
    {
      label: t("home.tile.field_tools", "Công cụ Thi công"),
      icon: <FluentFieldToolsIcon />,
      onClick: () => {
        loadSwitches();
        setFieldToolsOpen(true);
      },
    },
    {
      label: t("home.tile.sadp", "SADP Tools"),
      icon: <FluentSadpToolIcon />,
      onClick: () => setSadpOpen(true),
    },
    { label: t("home.tile.ai_roi", "AI An ninh & ROI"), icon: <FluentAiRoiIcon />, onClick: () => onNavigate("ai") },
    { label: t("home.tile.telegram", "Telegram & Gemini"), icon: <FluentTelegramGeminiIcon />, onClick: () => onNavigate("alerts") },
    { label: t("home.tile.lock", "Khóa Vận hành"), icon: <FluentRoleLockIcon />, onClick: onOpenRoleModal },
  ];

  const integrationApps: AppTile[] = [
    { label: t("home.tile.events", "Trung tâm Sự kiện"), icon: <FluentEventCenterIcon />, onClick: () => onNavigate("playback") },
    { label: t("home.tile.alerts", "Cảnh báo An ninh"), icon: <FluentSirenAlertIcon />, onClick: () => onNavigate("alerts") },
    { label: t("home.tile.mcp_vpn", "MCP & VPN"), icon: <FluentMcpVpnIcon />, onClick: () => onNavigate("mcp_vpn") },
    { label: t("home.tile.cloud_p2p", "Cloud, P2P & NVR"), icon: <FluentCloudNvrIcon />, onClick: () => onNavigate("cameras") },
    { label: t("home.tile.broadcast", "Phát thanh Loa"), icon: <FluentBroadcastIcon />, onClick: onOpenBroadcast },
    { label: t("home.tile.emap", "Bản đồ E-Map"), icon: <FluentEMapIcon />, onClick: () => onNavigate("emap") },
    { label: t("home.tile.reports", "Báo cáo An ninh"), icon: <FluentReportIcon />, onClick: () => onNavigate("reports") },
    { label: t("home.tile.docs", "Tài liệu & HD"), icon: <FluentDocsBookIcon />, onClick: () => onNavigate("docs") },
  ];

  const renderSection = (title: string, items: AppTile[]) => (
    <div className="mb-6">
      <div className="flex items-center gap-3 mb-3">
        <h3 className="text-[13.5px] font-bold text-slate-800 dark:text-slate-100 shrink-0 tracking-tight">
          {title}
        </h3>
        <div className="flex-1 section-line" />
      </div>
      <div className="cyber-tray px-2.5 py-3 inline-flex flex-wrap gap-1 max-w-full">
        {items.map((item) => (
          <button
            key={item.label}
            onClick={item.onClick}
            className="group relative w-[86px] xl:w-[94px] flex flex-col items-center justify-start gap-1.5 py-2 px-1 rounded-xl hover:bg-blue-50/80 dark:hover:bg-sky-950/45 transition-all"
          >
            {item.badge && (
              <span className="absolute top-1 right-2.5 min-w-[20px] h-[20px] px-1.5 rounded-full bg-blue-600 text-white text-[10px] font-bold flex items-center justify-center shadow-sm shadow-blue-500/40 z-10">
                {item.badge}
              </span>
            )}
            <div className="group-hover:scale-110 transition-transform duration-150">
              {item.icon}
            </div>
            <span className="text-[11.5px] font-semibold text-slate-700 dark:text-slate-200 text-center leading-snug">
              {item.label}
            </span>
          </button>
        ))}
      </div>
    </div>
  );

  return (
    <div className="h-full p-2.5 flex gap-2.5 overflow-hidden">
      {/* Center Radar Grid Workspace matching Images 3 & 4 */}
      <div className="flex-1 radar-canvas px-4 xl:px-6 py-4 overflow-y-auto min-w-0">
        {/* Top Status Pill Row */}
        <div className="flex flex-wrap items-center justify-between gap-2 pb-4 mb-5">
          <div className="flex flex-wrap items-center gap-2 text-xs">
            <button
              onClick={() => openInfraModal("cameras")}
              className="px-3.5 py-1.5 rounded-full bg-blue-50/90 dark:bg-[#132242] border border-blue-200/90 dark:border-[#253f72] font-bold text-blue-700 dark:text-sky-300 hover:border-blue-400 transition"
            >
              {stats?.online_count ?? 0} / {stats?.camera_count ?? cameras.length} Online
            </button>
            <span className="px-3.5 py-1.5 rounded-full bg-white/90 dark:bg-[#121c33] border border-slate-200/90 dark:border-[#23355c] font-semibold text-slate-700 dark:text-slate-300">
              {stats?.active_recordings ?? 0} luồng ghi
            </span>
            <span className="px-3.5 py-1.5 rounded-full bg-emerald-50/90 dark:bg-[#0d2723] border border-emerald-200 dark:border-emerald-800/80 font-semibold text-emerald-700 dark:text-emerald-400 flex items-center gap-1.5">
              <span className="w-1.5 h-1.5 rounded-full bg-emerald-500" />
              AI - {aiEnabled ? "Sẵn sàng (ONNX / Gemini)" : "Đang tạm dừng"}
            </span>
            <span
              className={`px-3.5 py-1.5 rounded-full border font-semibold ${
                stats?.go2rtc_running
                  ? "bg-white/90 dark:bg-[#121c33] border-slate-200/90 dark:border-[#23355c] text-slate-700 dark:text-slate-300"
                  : "bg-amber-50 dark:bg-amber-950/60 border-amber-300 dark:border-amber-700 text-amber-700 dark:text-amber-300"
              }`}
            >
              go2rtc :{stats?.go2rtc_port ?? 19840}
            </span>
            {stats?.mcp_running && (
              <span className="px-3 py-1.5 rounded-full bg-indigo-50 dark:bg-indigo-950/60 border border-indigo-200 dark:border-indigo-700 text-indigo-700 dark:text-indigo-300 font-semibold">
                MCP :{stats.mcp_port} ●
              </span>
            )}
          </div>

          <div className="flex items-center gap-2">
            <button
              onClick={() => {
                onRefresh();
                loadSwitches();
              }}
              className="btn-secondary rounded-xl px-3.5 py-1.5"
            >
              <RefreshCw className="w-3.5 h-3.5" />
              {t("home.refresh", "Làm mới")}
            </button>
            <button
              onClick={() => onOpenLive35(bestLiveLayout)}
              title={`Tự động chọn bố cục phù hợp với ${cameras.length} camera hiện có`}
              className="btn-primary rounded-xl px-4 py-1.5"
            >
              <LayoutGrid className="w-3.5 h-3.5" />
              {t("home.open_live", "Mở Giám sát")}
            </button>
          </div>
        </div>

        {renderSection(t("home.sec_video", "Ứng dụng Video"), videoApps)}
        {renderSection(t("home.sec_control", "Giám sát & Kiểm soát"), controlApps)}
        {renderSection(t("home.sec_integrations", "Ứng dụng & Tích hợp"), integrationApps)}
      </div>

      {/* Right Clean Maintenance & Operations Panel matching Images 3 & 4 */}
      <aside className="w-[192px] xl:w-[218px] shrink-0 hidden lg:flex flex-col gap-5 px-3.5 py-4 glass-panel-floating overflow-y-auto">
        <div>
          <h4 className="text-[13px] font-bold text-slate-800 dark:text-slate-100 mb-3">
            {t("home.sec_maint", "Bảo trì & Quản lý")}
          </h4>
          <div className="space-y-1">
            {[
              { label: t("home.maint.devices", "Quản lý thiết bị"), icon: HardDrive, fn: () => openInfraModal("cameras") },
              { label: t("home.maint.config", "Cấu hình"), icon: Settings, fn: onOpenSettings },
              { label: t("home.maint.history", "Lịch sử"), icon: Calendar, fn: () => onNavigate("playback") },
              { label: t("home.maint.roles", "Phân quyền"), icon: Users, fn: onOpenRoleModal },
              { label: t("home.maint.ai", "Cài đặt"), icon: Cpu, fn: () => onNavigate("ai") },
              { label: t("home.maint.backup", "Sao lưu"), icon: RotateCcw, fn: onOpenSettings },
            ].map((row) => {
              const Icon = row.icon;
              return (
                <button
                  key={row.label}
                  onClick={row.fn}
                  className="w-full flex items-center gap-2.5 py-2 px-2.5 rounded-xl text-[12.5px] font-medium text-slate-600 dark:text-slate-300 hover:bg-blue-50/90 dark:hover:bg-[#172543] hover:text-blue-600 dark:hover:text-sky-300 transition"
                >
                  <Icon className="w-4 h-4 text-slate-400 dark:text-slate-500 shrink-0 stroke-[1.75]" />
                  <span className="truncate">{row.label}</span>
                </button>
              );
            })}
          </div>
        </div>

        <div className="border-t border-slate-200/80 dark:border-[#1e3156] pt-4">
          <h4 className="text-[13px] font-bold text-slate-800 dark:text-slate-100 mb-3">
            Trợ lý Vận hành
          </h4>
          <div className="space-y-1">
            {[
              { label: "Quét thiết bị", icon: Search, fn: onQuickScanLan },
              {
                label: "Bộ Công cụ",
                icon: Wrench,
                fn: () => {
                  loadSwitches();
                  setFieldToolsOpen(true);
                },
              },
              {
                label: "SADP Tools",
                icon: Radar,
                fn: () => setSadpOpen(true),
              },
              { label: "Thêm mới", icon: Plus, fn: () => openInfraModal("nvrs") },
              { label: "Quản lý Kho", icon: BookOpen, fn: () => onNavigate("docs") },
            ].map((row) => {
              const Icon = row.icon;
              return (
                <button
                  key={row.label}
                  onClick={row.fn}
                  className="w-full flex items-center gap-2.5 py-2 px-2.5 rounded-xl text-[12.5px] font-medium text-slate-600 dark:text-slate-300 hover:bg-blue-50/90 dark:hover:bg-[#172543] hover:text-blue-600 dark:hover:text-sky-300 transition"
                >
                  <Icon className="w-4 h-4 text-slate-400 dark:text-slate-500 shrink-0 stroke-[1.75]" />
                  <span className="truncate">{row.label}</span>
                </button>
              );
            })}
          </div>
        </div>
      </aside>

      {/* ================================================================== */}
      {/* INFRASTRUCTURE HUB MODAL: CAMERA · ĐẦU THU NVR/DVR · SWITCH PoE    */}
      {/* ================================================================== */}
      {infraOpen && (
        <div className="fixed inset-0 z-40 bg-slate-950/55 backdrop-blur-sm flex items-center justify-center p-4">
          <div className="w-full max-w-5xl max-h-[88vh] rounded-2xl bg-white dark:bg-slate-900 border border-slate-200 dark:border-slate-700 shadow-2xl flex flex-col overflow-hidden">
            {/* Modal Header */}
            <div className="px-5 py-3.5 border-b border-slate-200 dark:border-slate-800 flex flex-wrap items-center justify-between gap-3 bg-slate-50/80 dark:bg-slate-900">
              <div className="flex items-center gap-3 flex-wrap">
                <div className="font-bold text-sm text-slate-800 dark:text-slate-100 flex items-center gap-2">
                  <Network className="w-4 h-4 text-blue-600 dark:text-blue-400" />
                  Quản lý &amp; Cấu hình Thiết bị Hạ tầng
                </div>
                <div className="inline-flex rounded-xl bg-slate-200/75 dark:bg-slate-800 p-0.5 text-xs font-semibold">
                  <button
                    onClick={() => setInfraTab("cameras")}
                    className={`px-3 py-1.5 rounded-lg flex items-center gap-1.5 transition ${
                      infraTab === "cameras"
                        ? "bg-white dark:bg-slate-700 text-blue-600 dark:text-blue-300 shadow-sm"
                        : "text-slate-600 dark:text-slate-400 hover:text-slate-800 dark:hover:text-slate-200"
                    }`}
                  >
                    <CameraIcon className="w-3.5 h-3.5" />
                    Camera ({cameras.length})
                  </button>
                  <button
                    onClick={() => setInfraTab("nvrs")}
                    className={`px-3 py-1.5 rounded-lg flex items-center gap-1.5 transition ${
                      infraTab === "nvrs"
                        ? "bg-white dark:bg-slate-700 text-blue-600 dark:text-blue-300 shadow-sm"
                        : "text-slate-600 dark:text-slate-400 hover:text-slate-800 dark:hover:text-slate-200"
                    }`}
                  >
                    <Server className="w-3.5 h-3.5" />
                    Đầu thu NVR/DVR ({nvrs.length})
                  </button>
                  <button
                    onClick={() => setInfraTab("poe")}
                    className={`px-3 py-1.5 rounded-lg flex items-center gap-1.5 transition ${
                      infraTab === "poe"
                        ? "bg-white dark:bg-slate-700 text-blue-600 dark:text-blue-300 shadow-sm"
                        : "text-slate-600 dark:text-slate-400 hover:text-slate-800 dark:hover:text-slate-200"
                    }`}
                  >
                    <Zap className="w-3.5 h-3.5" />
                    Switch PoE ({switches.length})
                  </button>
                </div>
              </div>

              <button
                onClick={() => setInfraOpen(false)}
                className="p-1.5 rounded-xl hover:bg-slate-200/70 dark:hover:bg-slate-800 text-slate-500 transition"
                title="Đóng"
              >
                <X className="w-4 h-4" />
              </button>
            </div>

            {/* Legacy IE / ActiveX Compatibility Bar (visible on Camera & NVR tabs) */}
            {(infraTab === "nvrs" || infraTab === "cameras") && (
              <div className="px-5 py-2.5 bg-amber-50/85 dark:bg-amber-950/35 border-b border-amber-200/70 dark:border-amber-800/60 flex flex-wrap items-center justify-between gap-2 text-[11.5px]">
                <div className="flex items-center gap-2 text-amber-900 dark:text-amber-200 min-w-0">
                  <Globe className="w-4 h-4 text-amber-600 dark:text-amber-400 shrink-0" />
                  <span className="font-semibold shrink-0">Hỗ trợ đầu thu / camera cũ cần IE (ActiveX):</span>
                  <span className="text-amber-800/90 dark:text-amber-300/90 truncate">
                    {ieCaps?.note ||
                      "Mở trực tiếp bằng IE 32-bit (COM ActiveX) không bị chuyển sang Edge, hoặc dùng nút Đồng bộ giờ / Reboot không cần IE."}
                  </span>
                </div>
                <div className="flex items-center gap-2 shrink-0">
                  <select
                    value={ieMode}
                    onChange={(e) => setIeMode(e.target.value as "ie_com" | "edge_ie")}
                    className="input-field !py-1 !px-2 !text-[11px] bg-white dark:bg-slate-800"
                    title="Chọn động cơ mở Web cho đầu thu đời cũ"
                  >
                    <option value="ie_com">IE 32-bit Gốc (ActiveX — Khuyên dùng)</option>
                    <option value="edge_ie">Microsoft Edge IE Mode</option>
                  </select>
                  <button
                    onClick={handleOpenIeOptions}
                    className="px-2.5 py-1 rounded-lg bg-white dark:bg-slate-800 border border-amber-300 dark:border-amber-700 text-amber-800 dark:text-amber-200 font-semibold hover:bg-amber-100/80 dark:hover:bg-amber-900/50 flex items-center gap-1 transition"
                    title="Mở Internet Options -> Security để bật ActiveX nếu trình duyệt chặn plugin đầu thu cũ"
                  >
                    <ShieldCheck className="w-3.5 h-3.5" />
                    Bật ActiveX (Windows)
                  </button>
                </div>
              </div>
            )}

            {/* Filter & Action Toolbar */}
            <div className="px-5 py-3 border-b border-slate-200/70 dark:border-slate-800 flex flex-wrap items-center justify-between gap-2">
              <div className="relative">
                <Search className="w-3.5 h-3.5 text-slate-400 absolute left-2.5 top-1/2 -translate-y-1/2 pointer-events-none" />
                <input
                  value={searchText}
                  onChange={(e) => setSearchText(e.target.value)}
                  placeholder="Tìm nhanh theo tên, IP, hãng, vị trí..."
                  className="input-field !pl-8 !py-1.5 !text-xs w-64"
                />
              </div>

              <div className="flex items-center gap-2 flex-wrap">
                {(infraTab === "cameras" || infraTab === "poe") && (
                  <button
                    onClick={handleCheckInfraHealth}
                    disabled={checkingHealth}
                    className="btn-secondary !py-1.5 !px-3 text-xs rounded-xl"
                  >
                    <CheckCircle2 className={`w-3.5 h-3.5 ${checkingHealth ? "animate-spin" : ""}`} />
                    {checkingHealth ? "Đang dò TCP..." : "Kiểm tra Online"}
                  </button>
                )}

                {infraTab === "cameras" && roleCaps.canManageDevices && (
                  <>
                    <button
                      onClick={() => {
                        setInfraOpen(false);
                        onQuickScanLan();
                      }}
                      className="btn-secondary !py-1.5 !px-3 text-xs rounded-xl"
                    >
                      <Search className="w-3.5 h-3.5" />
                      Quét LAN
                    </button>
                    <button
                      onClick={() => {
                        setInfraOpen(false);
                        onNavigate("cameras");
                      }}
                      className="btn-primary !py-1.5 !px-3 text-xs rounded-xl"
                    >
                      <Plus className="w-3.5 h-3.5" />
                      Thêm Camera mới
                    </button>
                  </>
                )}

                {infraTab === "nvrs" && roleCaps.canManageDevices && (
                  <button
                    onClick={() => setEditingNvr({ ...EMPTY_NVR })}
                    className="btn-primary !py-1.5 !px-3 text-xs rounded-xl"
                  >
                    <Plus className="w-3.5 h-3.5" />
                    Thêm Đầu thu NVR/DVR
                  </button>
                )}

                {infraTab === "poe" && roleCaps.canManageDevices && (
                  <button
                    onClick={() => setEditingSwitch({ ...EMPTY_POE_SWITCH })}
                    className="btn-primary !py-1.5 !px-3 text-xs rounded-xl"
                  >
                    <Plus className="w-3.5 h-3.5" />
                    Thêm Switch PoE
                  </button>
                )}
              </div>
            </div>

            {/* Modal Scrollable Content */}
            <div className="p-5 overflow-y-auto flex-1">
              {/* --- TAB 1: CAMERAS --- */}
              {infraTab === "cameras" && (
                <>
                  {filteredCameras.length === 0 ? (
                    <div className="py-12 text-center text-xs text-slate-500 dark:text-slate-400">
                      Chưa có camera nào khớp bộ lọc. Nhấn <b>Quét LAN</b> hoặc <b>Thêm Camera mới</b> để thêm thiết bị.
                    </div>
                  ) : (
                    <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
                      {filteredCameras.map((cam) => {
                        const webPort =
                          cam.onvif_port && cam.onvif_port !== 80 ? `:${cam.onvif_port}` : "";
                        const webUrl = `http://${cam.ip}${webPort}`;
                        return (
                          <div
                            key={cam.id}
                            className="rounded-xl border border-slate-200/90 dark:border-slate-700/80 bg-slate-50/60 dark:bg-slate-800/60 p-3.5 flex flex-col justify-between gap-2.5 hover:border-blue-400/70 transition"
                          >
                            <div className="flex items-start justify-between gap-2">
                              <div className="min-w-0">
                                <div className="flex items-center gap-1.5">
                                  <span
                                    className={`w-2 h-2 rounded-full shrink-0 ${
                                      cam.status === "online"
                                        ? "bg-emerald-500 shadow-[0_0_6px_rgba(16,185,129,0.7)]"
                                        : "bg-slate-400"
                                    }`}
                                  />
                                  <span className="text-xs font-bold text-slate-800 dark:text-slate-100 truncate">
                                    {cam.name}
                                  </span>
                                </div>
                                <div className="text-[11px] text-slate-500 dark:text-slate-400 mt-0.5 truncate">
                                  {cam.brand || "ONVIF"} {cam.model ? `· ${cam.model}` : ""} ·{" "}
                                  <span className="font-mono">
                                    {cam.ip}:{cam.port}
                                  </span>
                                </div>
                              </div>

                              <button
                                onClick={() => handleToggleCamProfile(cam)}
                                title="Bấm để chuyển nhanh SD / HD"
                                className={`px-2 py-0.5 rounded-md text-[10px] font-bold shrink-0 border transition ${
                                  cam.stream_profile === "main"
                                    ? "bg-blue-50 dark:bg-blue-950/60 border-blue-200 dark:border-blue-700 text-blue-700 dark:text-blue-300"
                                    : "bg-white dark:bg-slate-700 border-slate-200 dark:border-slate-600 text-slate-600 dark:text-slate-300"
                                }`}
                              >
                                {cam.stream_profile === "main" ? "HD" : "SD"}
                              </button>
                            </div>

                            <div className="flex flex-wrap items-center justify-between gap-1.5 pt-2 border-t border-slate-200/70 dark:border-slate-700/60">
                              <div className="flex items-center gap-1.5">
                                <button
                                  onClick={() => openWebUrl(webUrl, cam.name)}
                                  className="px-2 py-1 rounded-lg text-[11px] font-semibold bg-white dark:bg-slate-700 border border-slate-200 dark:border-slate-600 text-slate-700 dark:text-slate-200 hover:border-blue-400 flex items-center gap-1 transition"
                                  title={`Mở trình duyệt mặc định (${webUrl})`}
                                >
                                  <ExternalLink className="w-3 h-3" />
                                  Web
                                </button>
                                <button
                                  onClick={() => openWebInIe(webUrl, cam.name)}
                                  className="px-2 py-1 rounded-lg text-[11px] font-semibold bg-amber-50 dark:bg-amber-950/60 border border-amber-300 dark:border-amber-700 text-amber-800 dark:text-amber-300 hover:bg-amber-100 dark:hover:bg-amber-900/60 flex items-center gap-1 transition"
                                  title="Mở bằng Internet Explorer 32-bit (ActiveX) cho camera đời cũ"
                                >
                                  <Globe className="w-3 h-3" />
                                  Mở IE
                                </button>
                              </div>

                              <div className="flex items-center gap-1">
                                <button
                                  onClick={() => {
                                    setInfraOpen(false);
                                    onOpenLive35("4");
                                  }}
                                  className="p-1.5 rounded-lg hover:bg-blue-50 dark:hover:bg-blue-900/40 text-blue-600 dark:text-blue-400"
                                  title="Xem trực tiếp"
                                >
                                  <Play className="w-3.5 h-3.5" />
                                </button>
                                {roleCaps.canManageDevices && (
                                  <>
                                    <button
                                      onClick={() => setEditingCam({ ...cam })}
                                      className="p-1.5 rounded-lg hover:bg-slate-200/70 dark:hover:bg-slate-700 text-slate-600 dark:text-slate-300"
                                      title="Cấu hình nhanh Camera"
                                    >
                                      <Pencil className="w-3.5 h-3.5" />
                                    </button>
                                    <button
                                      onClick={() => handleDeleteCamera(cam)}
                                      className="p-1.5 rounded-lg hover:bg-rose-50 dark:hover:bg-rose-950/50 text-rose-500"
                                      title="Xóa Camera"
                                    >
                                      <Trash2 className="w-3.5 h-3.5" />
                                    </button>
                                  </>
                                )}
                              </div>
                            </div>
                          </div>
                        );
                      })}
                    </div>
                  )}
                </>
              )}

              {/* --- TAB 2: NVR / DVR --- */}
              {infraTab === "nvrs" && (
                <>
                  {filteredNvrs.length === 0 ? (
                    <div className="py-12 text-center text-xs text-slate-500 dark:text-slate-400 space-y-2">
                      <div>
                        Chưa có đầu thu NVR/DVR nào được lưu. Nhấn <b>+ Thêm Đầu thu NVR/DVR</b> để kết nối đầu ghi 4–64 kênh (Hikvision, Dahua, KBVision, XMeye, ONVIF...).
                      </div>
                      <div className="text-[11px] text-amber-700 dark:text-amber-300">
                        Mẹo cho đầu thu đời cũ cần Internet Explorer: sau khi thêm đầu thu, bấm <b>Mở IE (ActiveX)</b> để chạy plugin ActiveX gốc mà không bị chuyển sang Edge, hoặc dùng nút <b>Đồng bộ giờ / Reboot</b> không cần IE!
                      </div>
                    </div>
                  ) : (
                    <div className="space-y-3">
                      {filteredNvrs.map((nvr) => {
                        const webUrl = `http://${nvr.host}${
                          nvr.http_port && nvr.http_port !== 80 ? `:${nvr.http_port}` : ""
                        }`;
                        const linkedCams = cameras.filter((c) => c.nvr_id === nvr.id).length;
                        return (
                          <div
                            key={nvr.id}
                            className="rounded-xl border border-slate-200/90 dark:border-slate-700/80 bg-slate-50/60 dark:bg-slate-800/60 p-4 flex flex-col gap-3"
                          >
                            <div className="flex flex-wrap items-start justify-between gap-2">
                              <div>
                                <div className="flex items-center gap-2 flex-wrap">
                                  <span
                                    className={`w-2.5 h-2.5 rounded-full shrink-0 ${
                                      nvr.status === "online" ? "bg-emerald-500" : "bg-amber-400"
                                    }`}
                                  />
                                  <span className="text-xs font-bold text-slate-800 dark:text-slate-100">
                                    {nvr.name}
                                  </span>
                                  <span className="text-[10px] px-2 py-0.5 rounded-full bg-blue-50 dark:bg-blue-950/60 text-blue-700 dark:text-blue-300 font-semibold">
                                    {nvr.brand}
                                  </span>
                                  <span className="text-[10.5px] px-2 py-0.5 rounded-full bg-slate-200/70 dark:bg-slate-700 text-slate-700 dark:text-slate-200 font-semibold">
                                    {linkedCams || nvr.channel_count} kênh
                                  </span>
                                </div>
                                <div className="text-[11px] text-slate-500 dark:text-slate-400 mt-1 font-mono">
                                  {nvr.host} · HTTP:{nvr.http_port} · RTSP:{nvr.rtsp_port} · User:{" "}
                                  {nvr.username || "admin"}
                                </div>
                              </div>

                              <div className="flex items-center gap-1.5 flex-wrap">
                                <button
                                  onClick={() => openWebUrl(webUrl, nvr.name)}
                                  className="px-2.5 py-1.5 rounded-lg text-[11px] font-semibold bg-white dark:bg-slate-700 border border-slate-200 dark:border-slate-600 text-slate-700 dark:text-slate-200 hover:border-blue-400 flex items-center gap-1 transition"
                                >
                                  <ExternalLink className="w-3.5 h-3.5" />
                                  Web thường
                                </button>
                                <button
                                  onClick={() => openWebInIe(webUrl, nvr.name)}
                                  className="px-2.5 py-1.5 rounded-lg text-[11px] font-bold bg-amber-500 hover:bg-amber-600 text-white shadow-sm flex items-center gap-1 transition"
                                  title="Mở bằng Internet Explorer 32-bit (ActiveX) / Edge IE Mode cho đầu thu cũ"
                                >
                                  <Globe className="w-3.5 h-3.5" />
                                  Mở IE (ActiveX)
                                </button>
                              </div>
                            </div>

                            {/* No-IE Quick Actions Row */}
                            <div className="flex flex-wrap items-center justify-between gap-2 pt-2.5 border-t border-slate-200/70 dark:border-slate-700/60">
                              <div className="flex items-center gap-1.5 flex-wrap">
                                <span className="text-[10.5px] font-semibold text-slate-500 dark:text-slate-400 mr-1">
                                  Thao tác không cần IE:
                                </span>
                                <button
                                  onClick={() => handleNvrAction(nvr, "check")}
                                  disabled={nvrBusyId !== null}
                                  className="px-2.5 py-1 rounded-lg text-[11px] font-medium bg-white dark:bg-slate-700 border border-slate-200 dark:border-slate-600 hover:border-emerald-400 flex items-center gap-1 transition"
                                >
                                  <CheckCircle2 className="w-3 h-3 text-emerald-500" />
                                  {nvrBusyId === `${nvr.id}_check` ? "Đang dò..." : "Kiểm tra cổng"}
                                </button>
                                {roleCaps.canManageDevices && (
                                  <>
                                    <button
                                      onClick={() => handleNvrAction(nvr, "sync_time")}
                                      disabled={nvrBusyId !== null}
                                      className="px-2.5 py-1 rounded-lg text-[11px] font-medium bg-white dark:bg-slate-700 border border-slate-200 dark:border-slate-600 hover:border-blue-400 flex items-center gap-1 transition"
                                    >
                                      <Clock className="w-3 h-3 text-blue-500" />
                                      {nvrBusyId === `${nvr.id}_sync_time`
                                        ? "Đang đồng bộ..."
                                        : "Đồng bộ giờ"}
                                    </button>
                                    <button
                                      onClick={() => handleNvrAction(nvr, "reboot")}
                                      disabled={nvrBusyId !== null}
                                      className="px-2.5 py-1 rounded-lg text-[11px] font-medium bg-white dark:bg-slate-700 border border-slate-200 dark:border-slate-600 hover:border-rose-400 text-rose-600 dark:text-rose-400 flex items-center gap-1 transition"
                                    >
                                      <Power className="w-3 h-3" />
                                      {nvrBusyId === `${nvr.id}_reboot`
                                        ? "Đang gửi..."
                                        : "Reboot đầu thu"}
                                    </button>
                                  </>
                                )}
                              </div>

                              {roleCaps.canManageDevices && (
                                <div className="flex items-center gap-1">
                                  <button
                                    onClick={() => setEditingNvr({ ...nvr })}
                                    className="p-1.5 rounded-lg hover:bg-slate-200/70 dark:hover:bg-slate-700 text-slate-600 dark:text-slate-300"
                                    title="Sửa thông số đầu thu"
                                  >
                                    <Pencil className="w-3.5 h-3.5" />
                                  </button>
                                  <button
                                    onClick={() => handleDeleteNvr(nvr)}
                                    className="p-1.5 rounded-lg hover:bg-rose-50 dark:hover:bg-rose-950/50 text-rose-500"
                                    title="Xóa đầu thu"
                                  >
                                    <Trash2 className="w-3.5 h-3.5" />
                                  </button>
                                </div>
                              )}
                            </div>
                          </div>
                        );
                      })}
                    </div>
                  )}
                </>
              )}

              {/* --- TAB 3: SWITCH PoE --- */}
              {infraTab === "poe" && (
                <>
                  {filteredSwitches.length === 0 ? (
                    <div className="py-12 text-center text-xs text-slate-500 dark:text-slate-400">
                      Chưa có Switch PoE nào. Nhấn <b>+ Thêm Switch PoE</b> để quản lý sơ đồ cổng PoE, gán camera theo từng cổng, mở Web quản trị và khởi động lại nguồn PoE từ xa.
                    </div>
                  ) : (
                    <div className="space-y-3.5">
                      {filteredSwitches.map((sw) => {
                        const scheme = sw.use_https ? "https" : "http";
                        const portPart =
                          (sw.use_https && sw.http_port === 443) ||
                          (!sw.use_https && sw.http_port === 80)
                            ? ""
                            : `:${sw.http_port}`;
                        const webUrl = `${scheme}://${sw.ip}${portPart}`;
                        const portCount = Math.min(Math.max(sw.total_ports || 8, 4), 48);
                        const assignedCount = Object.keys(sw.port_notes || {}).filter(
                          (k) => sw.port_notes[k]?.trim()
                        ).length;

                        return (
                          <div
                            key={sw.id}
                            className="rounded-xl border border-slate-200/90 dark:border-slate-700/80 bg-slate-50/60 dark:bg-slate-800/60 p-4"
                          >
                            <div className="flex flex-wrap items-center justify-between gap-2 mb-3">
                              <div className="flex items-center gap-2 flex-wrap min-w-0">
                                <span
                                  className={`w-2.5 h-2.5 rounded-full shrink-0 ${
                                    sw.status === "online"
                                      ? "bg-emerald-500 shadow-[0_0_6px_rgba(16,185,129,0.7)]"
                                      : "bg-slate-400"
                                  }`}
                                />
                                <span className="text-xs font-bold text-slate-800 dark:text-slate-100">
                                  {sw.name}
                                </span>
                                <span className="text-[10px] px-2 py-0.5 rounded-full bg-indigo-50 dark:bg-indigo-950/60 text-indigo-700 dark:text-indigo-300 font-semibold">
                                  {sw.brand} {sw.model ? `· ${sw.model}` : ""}
                                </span>
                                <span className="text-[11px] font-mono text-slate-500 dark:text-slate-400">
                                  {sw.ip}:{sw.http_port}
                                </span>
                                <span className="text-[10.5px] text-slate-500 dark:text-slate-400">
                                  · {portCount} cổng · {sw.poe_budget_w}W · Đã gán {assignedCount}/{portCount}
                                  {sw.location ? ` · ${sw.location}` : ""}
                                </span>
                              </div>

                              <div className="flex items-center gap-1.5">
                                <button
                                  onClick={() => openWebUrl(webUrl, sw.name)}
                                  className="px-2.5 py-1 rounded-lg text-[11px] font-semibold bg-blue-50 dark:bg-blue-950/60 text-blue-600 dark:text-blue-300 hover:bg-blue-100 dark:hover:bg-blue-900/60 flex items-center gap-1 transition"
                                >
                                  <ExternalLink className="w-3 h-3" />
                                  Web Switch
                                </button>
                                <button
                                  onClick={() => openWebInIe(webUrl, sw.name)}
                                  className="px-2 py-1 rounded-lg text-[11px] font-semibold bg-amber-50 dark:bg-amber-950/60 text-amber-800 dark:text-amber-300 border border-amber-300 dark:border-amber-700 hover:bg-amber-100 flex items-center gap-1 transition"
                                  title="Mở bằng IE cho Switch quản trị đời cũ"
                                >
                                  <Globe className="w-3 h-3" />
                                  IE
                                </button>
                                {roleCaps.canManageDevices && (
                                  <>
                                    <button
                                      onClick={() => setEditingSwitch({ ...sw })}
                                      className="p-1.5 rounded-lg hover:bg-slate-200/70 dark:hover:bg-slate-700 text-slate-600 dark:text-slate-300"
                                      title="Cấu hình Switch PoE"
                                    >
                                      <Pencil className="w-3.5 h-3.5" />
                                    </button>
                                    <button
                                      onClick={() => handleDeleteSwitch(sw)}
                                      className="p-1.5 rounded-lg hover:bg-rose-50 dark:hover:bg-rose-950/50 text-rose-500"
                                      title="Xóa Switch PoE"
                                    >
                                      <Trash2 className="w-3.5 h-3.5" />
                                    </button>
                                  </>
                                )}
                              </div>
                            </div>

                            {/* Interactive PoE Port Grid */}
                            <div className="grid grid-cols-4 sm:grid-cols-8 lg:grid-cols-12 gap-1.5">
                              {Array.from({ length: portCount }, (_, idx) => {
                                const portNo = idx + 1;
                                const note = sw.port_notes?.[String(portNo)] || "";
                                return (
                                  <button
                                    key={portNo}
                                    onClick={() =>
                                      setPortDialog({
                                        sw,
                                        portNo,
                                        note,
                                        selectedCamId: "",
                                        rebooting: false,
                                      })
                                    }
                                    title={
                                      note
                                        ? `Cổng P${portNo}: ${note} — Bấm để cấu hình hoặc Reset PoE`
                                        : `Cổng P${portNo}: Trống — Bấm để gán camera hoặc Reset PoE`
                                    }
                                    className={`px-1.5 py-1.5 rounded-lg border text-left transition flex flex-col justify-between min-h-[44px] ${
                                      note
                                        ? "bg-emerald-50/95 dark:bg-emerald-950/45 border-emerald-300/80 dark:border-emerald-700/70 hover:border-emerald-500"
                                        : "bg-white/90 dark:bg-slate-900/50 border-slate-200/80 dark:border-slate-700/80 hover:border-blue-400"
                                    }`}
                                  >
                                    <div className="flex items-center justify-between w-full">
                                      <span className="text-[10px] font-bold text-slate-700 dark:text-slate-200">
                                        P{portNo}
                                      </span>
                                      <Zap
                                        className={`w-2.5 h-2.5 ${
                                          note ? "text-emerald-600 dark:text-emerald-400" : "text-slate-400"
                                        }`}
                                      />
                                    </div>
                                    <span className="text-[9.5px] leading-tight text-slate-600 dark:text-slate-300 truncate w-full">
                                      {note || "Trống"}
                                    </span>
                                  </button>
                                );
                              })}
                            </div>
                          </div>
                        );
                      })}
                    </div>
                  )}
                </>
              )}
            </div>
          </div>
        </div>
      )}

      {/* ============================================================== */}
      {/* SUB-MODAL 1: QUICK CAMERA CONFIGURATION                        */}
      {/* ============================================================== */}
      {editingCam && (
        <div className="fixed inset-0 z-50 bg-slate-950/55 backdrop-blur-sm flex items-center justify-center p-4">
          <div className="w-full max-w-lg rounded-2xl bg-white dark:bg-slate-900 border border-slate-200 dark:border-slate-700 shadow-2xl overflow-hidden">
            <div className="px-5 py-3.5 border-b border-slate-200 dark:border-slate-800 flex items-center justify-between">
              <div className="font-bold text-sm text-slate-800 dark:text-slate-100 flex items-center gap-2">
                <CameraIcon className="w-4 h-4 text-blue-600" />
                Cấu hình nhanh Camera
              </div>
              <button
                onClick={() => setEditingCam(null)}
                className="p-1 rounded-lg hover:bg-slate-100 dark:hover:bg-slate-800"
              >
                <X className="w-4 h-4" />
              </button>
            </div>
            <div className="p-5 grid grid-cols-2 gap-3 text-xs">
              <label className="col-span-2 space-y-1">
                <span className="font-semibold text-slate-600 dark:text-slate-300">Tên camera</span>
                <input
                  value={editingCam.name}
                  onChange={(e) => setEditingCam({ ...editingCam, name: e.target.value })}
                  className="input-field w-full"
                />
              </label>
              <label className="space-y-1">
                <span className="font-semibold text-slate-600 dark:text-slate-300">Địa chỉ IP</span>
                <input
                  value={editingCam.ip}
                  onChange={(e) => setEditingCam({ ...editingCam, ip: e.target.value })}
                  className="input-field w-full font-mono"
                />
              </label>
              <label className="space-y-1">
                <span className="font-semibold text-slate-600 dark:text-slate-300">Cổng RTSP / Web</span>
                <div className="grid grid-cols-2 gap-2">
                  <input
                    type="number"
                    value={editingCam.port}
                    onChange={(e) =>
                      setEditingCam({ ...editingCam, port: Number(e.target.value) || 554 })
                    }
                    className="input-field w-full"
                    placeholder="554"
                  />
                  <input
                    type="number"
                    value={editingCam.onvif_port}
                    onChange={(e) =>
                      setEditingCam({ ...editingCam, onvif_port: Number(e.target.value) || 80 })
                    }
                    className="input-field w-full"
                    placeholder="80"
                  />
                </div>
              </label>
              <label className="space-y-1">
                <span className="font-semibold text-slate-600 dark:text-slate-300">Tài khoản</span>
                <input
                  value={editingCam.username}
                  onChange={(e) => setEditingCam({ ...editingCam, username: e.target.value })}
                  className="input-field w-full"
                />
              </label>
              <label className="space-y-1">
                <span className="font-semibold text-slate-600 dark:text-slate-300">Mật khẩu</span>
                <input
                  type="password"
                  value={editingCam.password}
                  onChange={(e) => setEditingCam({ ...editingCam, password: e.target.value })}
                  className="input-field w-full"
                />
              </label>
              <label className="space-y-1">
                <span className="font-semibold text-slate-600 dark:text-slate-300">Luồng mặc định</span>
                <select
                  value={editingCam.stream_profile}
                  onChange={(e) =>
                    setEditingCam({ ...editingCam, stream_profile: e.target.value })
                  }
                  className="input-field w-full"
                >
                  <option value="sub">SD (Sub-stream — nhẹ máy)</option>
                  <option value="main">HD (Main-stream — nét cao)</option>
                </select>
              </label>
              <label className="space-y-1">
                <span className="font-semibold text-slate-600 dark:text-slate-300">Chế độ ghi hình</span>
                <select
                  value={editingCam.recording_mode}
                  onChange={(e) =>
                    setEditingCam({ ...editingCam, recording_mode: e.target.value })
                  }
                  className="input-field w-full"
                >
                  <option value="off">Tắt</option>
                  <option value="24x7">Ghi liên tục 24/7</option>
                  <option value="motion">Theo chuyển động</option>
                  <option value="ai">Theo sự kiện AI</option>
                </select>
              </label>
              <label className="col-span-2 space-y-1">
                <span className="font-semibold text-slate-600 dark:text-slate-300">Nhóm / Khu vực</span>
                <input
                  value={editingCam.group_name}
                  onChange={(e) => setEditingCam({ ...editingCam, group_name: e.target.value })}
                  className="input-field w-full"
                  placeholder="VD: Cổng chính, Nhà kho, Tầng 1..."
                />
              </label>
            </div>
            <div className="px-5 py-3.5 border-t border-slate-200 dark:border-slate-800 flex justify-between items-center">
              <button
                onClick={() => {
                  setEditingCam(null);
                  setInfraOpen(false);
                  onNavigate("cameras");
                }}
                className="text-xs font-semibold text-blue-600 dark:text-blue-400 hover:underline"
              >
                Mở cấu hình RTSP / ONVIF nâng cao →
              </button>
              <div className="flex gap-2">
                <button onClick={() => setEditingCam(null)} className="btn-secondary text-xs">
                  Hủy
                </button>
                <button
                  onClick={handleSaveQuickCam}
                  disabled={saving}
                  className="btn-primary text-xs"
                >
                  {saving ? "Đang lưu..." : "Lưu cấu hình"}
                </button>
              </div>
            </div>
          </div>
        </div>
      )}

      {/* ============================================================== */}
      {/* SUB-MODAL 2: ADD / EDIT NVR / DVR                              */}
      {/* ============================================================== */}
      {editingNvr && (
        <div className="fixed inset-0 z-50 bg-slate-950/55 backdrop-blur-sm flex items-center justify-center p-4">
          <div className="w-full max-w-lg rounded-2xl bg-white dark:bg-slate-900 border border-slate-200 dark:border-slate-700 shadow-2xl overflow-hidden">
            <div className="px-5 py-3.5 border-b border-slate-200 dark:border-slate-800 flex items-center justify-between">
              <div className="font-bold text-sm text-slate-800 dark:text-slate-100 flex items-center gap-2">
                <Server className="w-4 h-4 text-blue-600" />
                {editingNvr.id ? "Cấu hình Đầu thu NVR/DVR" : "Thêm Đầu thu NVR/DVR (4–64 kênh)"}
              </div>
              <button
                onClick={() => setEditingNvr(null)}
                className="p-1 rounded-lg hover:bg-slate-100 dark:hover:bg-slate-800"
              >
                <X className="w-4 h-4" />
              </button>
            </div>
            <div className="p-5 grid grid-cols-2 gap-3 text-xs">
              <label className="space-y-1">
                <span className="font-semibold text-slate-600 dark:text-slate-300">Tên đầu thu</span>
                <input
                  value={editingNvr.name}
                  onChange={(e) => setEditingNvr({ ...editingNvr, name: e.target.value })}
                  className="input-field w-full"
                  placeholder="VD: NVR Văn phòng 16 kênh"
                />
              </label>
              <label className="space-y-1">
                <span className="font-semibold text-slate-600 dark:text-slate-300">Hãng đầu thu</span>
                <select
                  value={editingNvr.brand}
                  onChange={(e) => setEditingNvr({ ...editingNvr, brand: e.target.value })}
                  className="input-field w-full"
                >
                  {NVR_BRANDS.map((b) => (
                    <option key={b} value={b}>
                      {b}
                    </option>
                  ))}
                </select>
              </label>
              <label className="space-y-1">
                <span className="font-semibold text-slate-600 dark:text-slate-300">IP / Tên miền DDNS</span>
                <input
                  value={editingNvr.host}
                  onChange={(e) => setEditingNvr({ ...editingNvr, host: e.target.value })}
                  className="input-field w-full font-mono"
                  placeholder="192.168.1.200"
                />
              </label>
              <label className="space-y-1">
                <span className="font-semibold text-slate-600 dark:text-slate-300">Số kênh (4–64)</span>
                <input
                  type="number"
                  min={1}
                  max={64}
                  value={editingNvr.channel_count}
                  onChange={(e) =>
                    setEditingNvr({
                      ...editingNvr,
                      channel_count: Math.min(64, Math.max(1, Number(e.target.value) || 4)),
                    })
                  }
                  className="input-field w-full"
                />
              </label>
              <label className="space-y-1">
                <span className="font-semibold text-slate-600 dark:text-slate-300">Cổng HTTP / Web</span>
                <input
                  type="number"
                  value={editingNvr.http_port}
                  onChange={(e) =>
                    setEditingNvr({ ...editingNvr, http_port: Number(e.target.value) || 80 })
                  }
                  className="input-field w-full"
                />
              </label>
              <label className="space-y-1">
                <span className="font-semibold text-slate-600 dark:text-slate-300">Cổng RTSP</span>
                <input
                  type="number"
                  value={editingNvr.rtsp_port}
                  onChange={(e) =>
                    setEditingNvr({ ...editingNvr, rtsp_port: Number(e.target.value) || 554 })
                  }
                  className="input-field w-full"
                />
              </label>
              <label className="space-y-1">
                <span className="font-semibold text-slate-600 dark:text-slate-300">Tài khoản</span>
                <input
                  value={editingNvr.username}
                  onChange={(e) => setEditingNvr({ ...editingNvr, username: e.target.value })}
                  className="input-field w-full"
                />
              </label>
              <label className="space-y-1">
                <span className="font-semibold text-slate-600 dark:text-slate-300">Mật khẩu</span>
                <input
                  type="password"
                  value={editingNvr.password}
                  onChange={(e) => setEditingNvr({ ...editingNvr, password: e.target.value })}
                  className="input-field w-full"
                />
              </label>
            </div>
            <div className="px-5 py-3.5 border-t border-slate-200 dark:border-slate-800 flex justify-end gap-2">
              <button onClick={() => setEditingNvr(null)} className="btn-secondary text-xs">
                Hủy
              </button>
              <button onClick={handleSaveNvr} disabled={saving} className="btn-primary text-xs">
                {saving ? "Đang dò kênh..." : "Lưu & Đồng bộ kênh"}
              </button>
            </div>
          </div>
        </div>
      )}

      {/* ============================================================== */}
      {/* SUB-MODAL 3: ADD / EDIT SWITCH PoE                             */}
      {/* ============================================================== */}
      {editingSwitch && (
        <div className="fixed inset-0 z-50 bg-slate-950/55 backdrop-blur-sm flex items-center justify-center p-4">
          <div className="w-full max-w-lg rounded-2xl bg-white dark:bg-slate-900 border border-slate-200 dark:border-slate-700 shadow-2xl overflow-hidden">
            <div className="px-5 py-3.5 border-b border-slate-200 dark:border-slate-800 flex items-center justify-between">
              <div className="font-bold text-sm text-slate-800 dark:text-slate-100 flex items-center gap-2">
                <Zap className="w-4 h-4 text-blue-600" />
                {editingSwitch.id ? "Cấu hình Switch PoE" : "Thêm Switch PoE mới"}
              </div>
              <button
                onClick={() => setEditingSwitch(null)}
                className="p-1 rounded-lg hover:bg-slate-100 dark:hover:bg-slate-800"
              >
                <X className="w-4 h-4" />
              </button>
            </div>
            <div className="p-5 grid grid-cols-2 gap-3 text-xs">
              <label className="space-y-1">
                <span className="font-semibold text-slate-600 dark:text-slate-300">Tên Switch PoE</span>
                <input
                  value={editingSwitch.name}
                  onChange={(e) => setEditingSwitch({ ...editingSwitch, name: e.target.value })}
                  className="input-field w-full"
                  placeholder="VD: Switch PoE Tủ Rack Tầng 1"
                />
              </label>
              <label className="space-y-1">
                <span className="font-semibold text-slate-600 dark:text-slate-300">Hãng sản xuất</span>
                <select
                  value={editingSwitch.brand}
                  onChange={(e) => setEditingSwitch({ ...editingSwitch, brand: e.target.value })}
                  className="input-field w-full"
                >
                  {POE_BRANDS.map((b) => (
                    <option key={b} value={b}>
                      {b}
                    </option>
                  ))}
                </select>
              </label>
              <label className="space-y-1">
                <span className="font-semibold text-slate-600 dark:text-slate-300">Model / Mã thiết bị</span>
                <input
                  value={editingSwitch.model}
                  onChange={(e) => setEditingSwitch({ ...editingSwitch, model: e.target.value })}
                  className="input-field w-full"
                  placeholder="VD: DS-3E1318P-EI / TL-SG1016PE"
                />
              </label>
              <label className="space-y-1">
                <span className="font-semibold text-slate-600 dark:text-slate-300">Vị trí lắp đặt</span>
                <input
                  value={editingSwitch.location}
                  onChange={(e) => setEditingSwitch({ ...editingSwitch, location: e.target.value })}
                  className="input-field w-full"
                  placeholder="VD: Phòng kỹ thuật / Tủ điện cổng"
                />
              </label>
              <label className="space-y-1">
                <span className="font-semibold text-slate-600 dark:text-slate-300">Địa chỉ IP quản trị</span>
                <input
                  value={editingSwitch.ip}
                  onChange={(e) => setEditingSwitch({ ...editingSwitch, ip: e.target.value })}
                  className="input-field w-full font-mono"
                  placeholder="192.168.1.250"
                />
              </label>
              <label className="space-y-1">
                <span className="font-semibold text-slate-600 dark:text-slate-300">Cổng Web &amp; HTTPS</span>
                <div className="flex items-center gap-2">
                  <input
                    type="number"
                    value={editingSwitch.http_port}
                    onChange={(e) =>
                      setEditingSwitch({
                        ...editingSwitch,
                        http_port: Number(e.target.value) || 80,
                      })
                    }
                    className="input-field w-full"
                  />
                  <label className="flex items-center gap-1.5 text-[11px] font-medium shrink-0 cursor-pointer">
                    <input
                      type="checkbox"
                      checked={editingSwitch.use_https}
                      onChange={(e) =>
                        setEditingSwitch({
                          ...editingSwitch,
                          use_https: e.target.checked,
                          http_port: e.target.checked
                            ? editingSwitch.http_port === 80
                              ? 443
                              : editingSwitch.http_port
                            : editingSwitch.http_port === 443
                            ? 80
                            : editingSwitch.http_port,
                        })
                      }
                    />
                    HTTPS
                  </label>
                </div>
              </label>
              <label className="space-y-1">
                <span className="font-semibold text-slate-600 dark:text-slate-300">Số cổng PoE</span>
                <select
                  value={editingSwitch.total_ports}
                  onChange={(e) =>
                    setEditingSwitch({ ...editingSwitch, total_ports: Number(e.target.value) })
                  }
                  className="input-field w-full"
                >
                  {[4, 8, 16, 24, 48].map((n) => (
                    <option key={n} value={n}>
                      {n} cổng PoE
                    </option>
                  ))}
                </select>
              </label>
              <label className="space-y-1">
                <span className="font-semibold text-slate-600 dark:text-slate-300">Tổng công suất PoE (W)</span>
                <input
                  type="number"
                  value={editingSwitch.poe_budget_w}
                  onChange={(e) =>
                    setEditingSwitch({
                      ...editingSwitch,
                      poe_budget_w: Number(e.target.value) || 120,
                    })
                  }
                  className="input-field w-full"
                />
              </label>
              <label className="space-y-1">
                <span className="font-semibold text-slate-600 dark:text-slate-300">Tài khoản quản trị</span>
                <input
                  value={editingSwitch.username}
                  onChange={(e) => setEditingSwitch({ ...editingSwitch, username: e.target.value })}
                  className="input-field w-full"
                  placeholder="admin"
                />
              </label>
              <label className="space-y-1">
                <span className="font-semibold text-slate-600 dark:text-slate-300">Mật khẩu (Reset PoE API)</span>
                <input
                  type="password"
                  value={editingSwitch.password}
                  onChange={(e) => setEditingSwitch({ ...editingSwitch, password: e.target.value })}
                  className="input-field w-full"
                />
              </label>
            </div>
            <div className="px-5 py-3.5 border-t border-slate-200 dark:border-slate-800 flex justify-end gap-2">
              <button onClick={() => setEditingSwitch(null)} className="btn-secondary text-xs">
                Hủy
              </button>
              <button onClick={handleSaveSwitch} disabled={saving} className="btn-primary text-xs">
                {saving ? "Đang kiểm tra & lưu..." : "Lưu Switch PoE"}
              </button>
            </div>
          </div>
        </div>
      )}

      {/* ============================================================== */}
      {/* SUB-MODAL 4: PoE PORT ASSIGNMENT & POWER-CYCLE                 */}
      {/* ============================================================== */}
      {portDialog && (
        <div className="fixed inset-0 z-50 bg-slate-950/55 backdrop-blur-sm flex items-center justify-center p-4">
          <div className="w-full max-w-md rounded-2xl bg-white dark:bg-slate-900 border border-slate-200 dark:border-slate-700 shadow-2xl overflow-hidden">
            <div className="px-5 py-3.5 border-b border-slate-200 dark:border-slate-800 flex items-center justify-between">
              <div className="font-bold text-sm text-slate-800 dark:text-slate-100 flex items-center gap-2">
                <Zap className="w-4 h-4 text-emerald-500" />
                Cổng P{portDialog.portNo} · {portDialog.sw.name}
              </div>
              <button
                onClick={() => setPortDialog(null)}
                className="p-1 rounded-lg hover:bg-slate-100 dark:hover:bg-slate-800"
              >
                <X className="w-4 h-4" />
              </button>
            </div>
            <div className="p-5 space-y-3.5 text-xs">
              {cameras.length > 0 && (
                <label className="block space-y-1">
                  <span className="font-semibold text-slate-600 dark:text-slate-300">
                    Chọn nhanh Camera cắm vào cổng P{portDialog.portNo}
                  </span>
                  <select
                    value={portDialog.selectedCamId}
                    onChange={(e) => {
                      const camId = e.target.value;
                      const found = cameras.find((c) => c.id === camId);
                      setPortDialog({
                        ...portDialog,
                        selectedCamId: camId,
                        note: found ? `${found.name} (${found.ip})` : portDialog.note,
                      });
                    }}
                    disabled={!roleCaps.canManageDevices}
                    className="input-field w-full"
                  >
                    <option value="">-- Chọn từ danh sách Camera đã lưu --</option>
                    {cameras.map((c) => (
                      <option key={c.id} value={c.id}>
                        {c.name} ({c.ip})
                      </option>
                    ))}
                  </select>
                </label>
              )}

              <label className="block space-y-1">
                <span className="font-semibold text-slate-600 dark:text-slate-300">
                  Nhãn / Thiết bị đấu nối (để trống nếu rút dây)
                </span>
                <input
                  value={portDialog.note}
                  onChange={(e) => setPortDialog({ ...portDialog, note: e.target.value })}
                  disabled={!roleCaps.canManageDevices}
                  className="input-field w-full"
                  placeholder="VD: Cam Cổng Chính (192.168.1.101) hoặc Uplink NVR"
                />
              </label>

              {roleCaps.canManageDevices && (
                <div className="pt-2 border-t border-slate-200 dark:border-slate-800">
                  <div className="text-[11px] text-slate-500 dark:text-slate-400 mb-2">
                    Khởi động lại nguồn PoE từ xa (hỗ trợ Managed Switch Hikvision ISAPI / Dahua CGI; các hãng khác mở Web Switch):
                  </div>
                  <button
                    onClick={handleRebootPort}
                    disabled={portDialog.rebooting}
                    className="w-full py-2 px-3 rounded-xl bg-amber-50 dark:bg-amber-950/50 border border-amber-300 dark:border-amber-700 text-amber-800 dark:text-amber-300 font-semibold hover:bg-amber-100 dark:hover:bg-amber-900/60 flex items-center justify-center gap-2 transition"
                  >
                    <Power className="w-3.5 h-3.5" />
                    {portDialog.rebooting
                      ? `Đang gửi lệnh Reset PoE cổng P${portDialog.portNo}...`
                      : `Reset nguồn PoE cổng P${portDialog.portNo}`}
                  </button>
                </div>
              )}
            </div>
            <div className="px-5 py-3.5 border-t border-slate-200 dark:border-slate-800 flex justify-end gap-2">
              <button onClick={() => setPortDialog(null)} className="btn-secondary text-xs">
                Đóng
              </button>
              {roleCaps.canManageDevices && (
                <button
                  onClick={handleSavePortNote}
                  disabled={saving}
                  className="btn-primary text-xs"
                >
                  {saving ? "Đang lưu..." : "Lưu ghi chú cổng"}
                </button>
              )}
            </div>
          </div>
        </div>
      )}
      {/* ============================================================== */}
      {/* FIELD TECHNICIAN TOOLKIT MODAL                                 */}
      {/* ============================================================== */}
      {fieldToolsOpen && (
        <FieldToolsModal
          cameras={cameras}
          nvrs={nvrs}
          switches={switches}
          onClose={() => setFieldToolsOpen(false)}
          onNotify={onNotify}
        />
      )}

      {/* ============================================================== */}
      {/* SADP / CONFIGTOOL MULTI-VENDOR MODAL                           */}
      {/* ============================================================== */}
      {sadpOpen && (
        <SadpToolsModal
          onClose={() => setSadpOpen(false)}
          onRefreshApp={onRefresh}
          onNotify={onNotify}
        />
      )}
    </div>
  );
};
