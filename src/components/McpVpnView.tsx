import React, { useEffect, useRef, useState } from "react";
import {
  Copy,
  Eye,
  EyeOff,
  ExternalLink,
  FolderOpen,
  Globe,
  KeyRound,
  Plus,
  RefreshCw,
  Save,
  Server,
  ShieldCheck,
  Trash2,
} from "lucide-react";
import { api } from "../api";
import type {
  BinaryStatus,
  CloudAccountEntry,
  CloudAccountsStore,
  CloudQuotaStats,
  McpConfig,
  RemoteSite,
  VpnDiagnostics,
  WebAppConfig,
  WebAppStatus,
  WebhookConfig,
} from "../types";

interface McpVpnViewProps {
  binaries: BinaryStatus | null;
  onRefresh: () => void;
  onNotify: (msg: string) => void;
}

const DEFAULT_ACCOUNTS: Record<string, CloudAccountEntry> = {
  imou: {
    provider: "imou",
    region: "openapi-sg.easy4ip.com",
    auth_mode: "openapi",
    account: "",
    secret: "",
    otp: "",
    prefer_tcp: true,
    connected: false,
    status_text: "Chưa kết nối tài khoản IMOU.",
    access_token: "",
    synced_devices: [],
  },
  hik_connect: {
    provider: "hik_connect",
    region: "isgp.hikcentralconnect.com",
    auth_mode: "hik_openapi",
    account: "",
    secret: "",
    otp: "",
    prefer_tcp: true,
    connected: false,
    status_text: "Chưa liên kết",
    access_token: "",
    synced_devices: [],
  },
  dmss: {
    provider: "dmss",
    region: "openapi-sg.easy4ip.com",
    auth_mode: "openapi",
    account: "",
    secret: "",
    otp: "",
    prefer_tcp: true,
    connected: false,
    status_text: "Chưa liên kết",
    access_token: "",
    synced_devices: [],
  },
  ezviz: {
    provider: "ezviz",
    region: "isgpopen.ezvizlife.com",
    auth_mode: "ezviz_openapi",
    account: "",
    secret: "",
    otp: "",
    prefer_tcp: true,
    connected: false,
    status_text: "Chưa liên kết",
    access_token: "",
    synced_devices: [],
  },
  xiaomi: {
    provider: "xiaomi",
    region: "sg",
    auth_mode: "mi_cloud",
    account: "",
    secret: "",
    otp: "",
    prefer_tcp: false,
    connected: false,
    status_text: "Chưa liên kết",
    access_token: "",
    synced_devices: [],
  },
};

export const McpVpnView: React.FC<McpVpnViewProps> = ({
  binaries,
  onRefresh,
  onNotify,
}) => {
  const [accounts, setAccounts] = useState<Record<string, CloudAccountEntry>>(DEFAULT_ACCOUNTS);
  const [sites, setSites] = useState<RemoteSite[]>([]);
  const [newSiteName, setNewSiteName] = useState("");
  const [newSiteSubnet, setNewSiteSubnet] = useState("192.168.10.0/24");

  const [vpnDiag, setVpnDiag] = useState<VpnDiagnostics | null>(null);
  const [diagLoading, setDiagLoading] = useState(false);
  const [busyProvider, setBusyProvider] = useState<string | null>(null);
  const [bindForms, setBindForms] = useState<
    Record<string, { open: boolean; serial: string; code: string }>
  >({
    imou: { open: false, serial: "", code: "" },
    dmss: { open: false, serial: "", code: "" },
    ezviz: { open: false, serial: "", code: "" },
  });
  const [addingCloudDev, setAddingCloudDev] = useState<string | null>(null);

  const [vpnForm, setVpnForm] = useState({
    vpnType: "Tailscale",
    siteId: "",
    name: "",
    ip: "",
    subnet: "192.168.10.0/24",
    brand: "Dahua",
    rtspPort: 554,
    onvifPort: 80,
    username: "admin",
    password: "",
  });
  const [routeMsg, setRouteMsg] = useState("");

  const [mcp, setMcp] = useState<McpConfig>({
    enabled: false,
    host: "127.0.0.1",
    port: 3840,
    bearer_token: "",
    allow_status: true,
    allow_snapshot: true,
    allow_ptz: true,
  });
  const [showMcpToken, setShowMcpToken] = useState(false);
  const [webCfg, setWebCfg] = useState<WebAppConfig>({
    enabled: false,
    port: 8088,
    pin: "",
    viewer_pin: "",
    allow_ptz: true,
  });
  const [webStatus, setWebStatus] = useState<WebAppStatus | null>(null);
  const [quotaStats, setQuotaStats] = useState<CloudQuotaStats | null>(null);
  const [webhookCfg, setWebhookCfg] = useState<WebhookConfig>({
    enabled: false,
    secret: "",
    tunnel_url: "",
  });
  const [guideTab, setGuideTab] = useState<"imou" | "tailscale" | "wireguard" | "faq">("imou");

  const refreshQuota = () => {
    api.getCloudQuotaStats().then(setQuotaStats).catch(() => {});
  };

  const remoteFormRef = useRef<HTMLDivElement | null>(null);
  const guideRef = useRef<HTMLDivElement | null>(null);

  const runVpnDiagnose = async (silent = false) => {
    setDiagLoading(true);
    try {
      const diag = await api.diagnoseVpnStatus();
      setVpnDiag(diag);
      if (!silent) onNotify("Đã cập nhật chẩn đoán Tailscale, WireGuard & bảng định tuyến IPv4");
    } catch (e) {
      if (!silent) onNotify(`Lỗi chẩn đoán VPN: ${e}`);
    } finally {
      setDiagLoading(false);
    }
  };

  useEffect(() => {
    api.getMcpConfig().then(setMcp).catch(() => {});
    api.getWebappConfig().then(setWebCfg).catch(() => {});
    api.getWebappStatus().then(setWebStatus).catch(() => {});
    api.getWebhookConfig().then(setWebhookCfg).catch(() => {});
    refreshQuota();
    api
      .getCloudAccounts()
      .then((store) => {
        if (store.accounts?.length) {
          const merged = { ...DEFAULT_ACCOUNTS };
          for (const a of store.accounts) {
            merged[a.provider] = { ...(DEFAULT_ACCOUNTS[a.provider] || a), ...a };
          }
          setAccounts(merged);
        }
        if (store.sites) setSites(store.sites);
      })
      .catch(() => {});
    runVpnDiagnose(true);
  }, []);

  const persistStore = async (
    nextAccounts: Record<string, CloudAccountEntry>,
    nextSites: RemoteSite[] = sites
  ) => {
    const payload: CloudAccountsStore = {
      accounts: Object.values(nextAccounts),
      sites: nextSites,
    };
    await api.saveCloudAccounts(payload).catch(() => {});
  };

  const updateAcc = (key: string, patch: Partial<CloudAccountEntry>) => {
    setAccounts((prev) => ({
      ...prev,
      [key]: { ...prev[key], ...patch },
    }));
  };

  const handleConnectEasy4ip = async (key: "imou" | "dmss", label: string) => {
    const acc = accounts[key];
    setBusyProvider(key);
    try {
      const token = await api.connectImouOpenapi(acc.region, acc.account, acc.secret);
      const updated = {
        ...accounts,
        [key]: {
          ...acc,
          connected: true,
          access_token: token,
          status_text: `Đã kết nối OpenAPI (${acc.region}) · Token sẵn sàng`,
        },
      };
      setAccounts(updated);
      await persistStore(updated);
      refreshQuota();
      onNotify(`Kết nối ${label} OpenAPI thành công!`);
    } catch (e) {
      updateAcc(key, { status_text: String(e), connected: false });
      onNotify(String(e));
    } finally {
      setBusyProvider(null);
    }
  };

  const handleSyncEasy4ip = async (key: "imou" | "dmss", label: string) => {
    const acc = accounts[key];
    if (!acc.access_token) {
      onNotify(`Hãy nhấn 'Kết nối OpenAPI' để lấy Token ${label} trước khi đồng bộ`);
      return;
    }
    setBusyProvider(key);
    try {
      const devices = await api.syncImouDevices(
        acc.region,
        acc.account,
        acc.secret,
        acc.access_token
      );
      const updated = {
        ...accounts,
        [key]: {
          ...acc,
          synced_devices: devices,
          status_text:
            devices.length > 0
              ? `Đã đồng bộ ${devices.length} thiết bị từ ${label} Cloud.`
              : `Kết nối OK nhưng chưa có thiết bị nào trên ${label} Open Platform (dùng '+ Gắn camera' bên dưới).`,
        },
      };
      setAccounts(updated);
      await persistStore(updated);
      refreshQuota();
      onNotify(
        devices.length > 0
          ? `Đồng bộ thành công ${devices.length} thiết bị ${label} Cloud`
          : `${label} Cloud hiện có 0 thiết bị — dùng nút '+ Gắn camera' để thêm bằng Serial & Safety Code`
      );
    } catch (e) {
      updateAcc(key, { status_text: String(e) });
      onNotify(String(e));
    } finally {
      setBusyProvider(null);
    }
  };

  const handleBindEasy4ip = async (key: "imou" | "dmss", label: string) => {
    const acc = accounts[key];
    const bf = bindForms[key];
    if (!acc.access_token) {
      onNotify(`Hãy kết nối ${label} OpenAPI trước khi gắn camera`);
      return;
    }
    if (!bf?.serial.trim()) {
      onNotify("Vui lòng nhập Serial Number (S/N) in trên tem camera");
      return;
    }
    setBusyProvider(key);
    try {
      const msg = await api.bindImouDevice(
        acc.region,
        acc.account,
        acc.secret,
        acc.access_token,
        bf.serial.trim(),
        bf.code.trim()
      );
      onNotify(msg);
      setBindForms((prev) => ({ ...prev, [key]: { open: false, serial: "", code: "" } }));
      await handleSyncEasy4ip(key, label);
    } catch (e) {
      onNotify(`Lỗi gắn camera ${label}: ${String(e)}`);
    } finally {
      setBusyProvider(null);
    }
  };

  const handleAddEasy4ipLive = async (
    key: "imou" | "dmss",
    brand: string,
    dev: { device_id: string; name: string; model: string }
  ) => {
    const acc = accounts[key];
    setAddingCloudDev(dev.device_id);
    onNotify(`Đang khởi tạo luồng Live Cloud (HLS) cho ${dev.name}...`);
    try {
      const saved = await api.addImouCloudCamera(
        acc.region,
        acc.account,
        acc.secret,
        acc.access_token,
        dev.device_id,
        dev.name,
        dev.model,
        brand
      );
      onRefresh();
      onNotify(`Đã thêm "${saved.name}" vào tab Giám sát (xem Online qua Cloud HLS)!`);
    } catch (e) {
      onNotify(String(e));
    } finally {
      setAddingCloudDev(null);
    }
  };

  const handleConnectEzviz = async () => {
    const acc = accounts.ezviz;
    setBusyProvider("ezviz");
    try {
      const [token, areaDomain] = await api.connectEzvizOpenapi(
        acc.region,
        acc.account,
        acc.secret
      );
      const updated = {
        ...accounts,
        ezviz: {
          ...acc,
          region: areaDomain || acc.region,
          connected: true,
          access_token: token,
          status_text: `Đã kết nối EZVIZ OpenAPI (${areaDomain || acc.region}) · Token sẵn sàng`,
        },
      };
      setAccounts(updated);
      await persistStore(updated);
      onNotify("Kết nối EZVIZ OpenAPI thành công!");
    } catch (e) {
      updateAcc("ezviz", { status_text: String(e), connected: false });
      onNotify(String(e));
    } finally {
      setBusyProvider(null);
    }
  };

  const handleSyncEzviz = async () => {
    const acc = accounts.ezviz;
    if (!acc.access_token) {
      onNotify("Hãy nhấn 'Kết nối OpenAPI' để lấy Token EZVIZ trước");
      return;
    }
    setBusyProvider("ezviz");
    try {
      const devices = await api.syncEzvizDevices(acc.region, acc.access_token);
      const updated = {
        ...accounts,
        ezviz: {
          ...acc,
          synced_devices: devices,
          status_text: `Đã đồng bộ ${devices.length} thiết bị từ EZVIZ Cloud.`,
        },
      };
      setAccounts(updated);
      await persistStore(updated);
      onNotify(`Đồng bộ thành công ${devices.length} thiết bị EZVIZ Cloud`);
    } catch (e) {
      updateAcc("ezviz", { status_text: String(e) });
      onNotify(String(e));
    } finally {
      setBusyProvider(null);
    }
  };

  const handleBindEzviz = async () => {
    const acc = accounts.ezviz;
    const bf = bindForms.ezviz;
    if (!acc.access_token) {
      onNotify("Hãy kết nối EZVIZ OpenAPI trước khi gắn camera");
      return;
    }
    if (!bf?.serial.trim() || !bf?.code.trim()) {
      onNotify("Vui lòng nhập đầy đủ Device Serial và Verification Code của EZVIZ");
      return;
    }
    setBusyProvider("ezviz");
    try {
      const msg = await api.bindEzvizDevice(
        acc.region,
        acc.access_token,
        bf.serial.trim(),
        bf.code.trim()
      );
      onNotify(msg);
      setBindForms((prev) => ({ ...prev, ezviz: { open: false, serial: "", code: "" } }));
      await handleSyncEzviz();
    } catch (e) {
      onNotify(String(e));
    } finally {
      setBusyProvider(null);
    }
  };

  const handleAddEzvizLive = async (dev: { device_id: string; name: string; model: string }) => {
    const acc = accounts.ezviz;
    setAddingCloudDev(dev.device_id);
    onNotify(`Đang lấy link Live Cloud (HLS) cho EZVIZ ${dev.name}...`);
    try {
      const saved = await api.addEzvizCloudCamera(
        acc.region,
        acc.access_token,
        dev.device_id,
        dev.name,
        dev.model,
        acc.otp || ""
      );
      onRefresh();
      onNotify(`Đã thêm "${saved.name}" vào tab Giám sát (xem Online qua EZVIZ Cloud)!`);
    } catch (e) {
      onNotify(String(e));
    } finally {
      setAddingCloudDev(null);
    }
  };

  const handleConnectHik = async () => {
    const acc = accounts.hik_connect;
    setBusyProvider("hik_connect");
    try {
      const [token, areaDomain] = await api.connectHikOpenapi(
        acc.region,
        acc.account,
        acc.secret
      );
      const updated = {
        ...accounts,
        hik_connect: {
          ...acc,
          region: areaDomain || acc.region,
          connected: true,
          access_token: token,
          status_text: `Đã kết nối Hik-Connect OpenAPI (${areaDomain || acc.region}) · Token sẵn sàng`,
        },
      };
      setAccounts(updated);
      await persistStore(updated);
      onNotify("Kết nối HikCentral / Hik-Connect OpenAPI thành công!");
    } catch (e) {
      updateAcc("hik_connect", { status_text: String(e), connected: false });
      onNotify(String(e));
    } finally {
      setBusyProvider(null);
    }
  };

  const handleSyncHik = async () => {
    const acc = accounts.hik_connect;
    if (!acc.access_token) {
      onNotify("Hãy nhấn 'Kết nối OpenAPI' để lấy Token Hik-Connect trước");
      return;
    }
    setBusyProvider("hik_connect");
    try {
      const devices = await api.syncHikDevices(acc.region, acc.access_token);
      const updated = {
        ...accounts,
        hik_connect: {
          ...acc,
          synced_devices: devices,
          status_text: `Đã đồng bộ ${devices.length} thiết bị từ Hik-Connect Cloud.`,
        },
      };
      setAccounts(updated);
      await persistStore(updated);
      onNotify(`Đồng bộ thành công ${devices.length} thiết bị Hik-Connect Cloud`);
    } catch (e) {
      updateAcc("hik_connect", { status_text: String(e) });
      onNotify(String(e));
    } finally {
      setBusyProvider(null);
    }
  };

  const handleAddHikLive = async (dev: { device_id: string; name: string; model: string }) => {
    const acc = accounts.hik_connect;
    setAddingCloudDev(dev.device_id);
    onNotify(`Đang lấy luồng Live Cloud (HLS) cho Hikvision ${dev.name}...`);
    try {
      const saved = await api.addHikCloudCamera(
        acc.region,
        acc.access_token,
        dev.device_id,
        dev.name,
        dev.model
      );
      onRefresh();
      onNotify(`Đã thêm "${saved.name}" vào tab Giám sát (xem Online qua Hik-Connect Cloud)!`);
    } catch (e) {
      onNotify(String(e));
    } finally {
      setAddingCloudDev(null);
    }
  };

  const handleCloudDisconnect = async (key: string, label: string) => {
    const acc = accounts[key];
    const updated = {
      ...accounts,
      [key]: {
        ...acc,
        connected: false,
        access_token: "",
        synced_devices: [],
        status_text: key === "imou" ? "Chưa kết nối tài khoản IMOU." : "Chưa liên kết",
      },
    };
    setAccounts(updated);
    await persistStore(updated);
    onNotify(`Đã ngắt liên kết ${label}`);
  };

  const jumpToRemoteRtsp = (brand: string) => {
    setVpnForm((prev) => ({ ...prev, brand }));
    remoteFormRef.current?.scrollIntoView({ behavior: "smooth", block: "center" });
  };

  const handleAddSite = async () => {
    if (!newSiteName.trim()) return;
    const site: RemoteSite = {
      id: `site_${Date.now()}`,
      name: newSiteName.trim(),
      vpn_type: vpnForm.vpnType,
      subnet: newSiteSubnet.trim() || "192.168.10.0/24",
    };
    const nextSites = [...sites, site];
    setSites(nextSites);
    setNewSiteName("");
    await persistStore(accounts, nextSites);
    onNotify(`Đã thêm địa điểm từ xa "${site.name}"`);
  };

  const handleDeleteSite = async (id: string) => {
    const nextSites = sites.filter((s) => s.id !== id);
    setSites(nextSites);
    await persistStore(accounts, nextSites);
  };

  const handleTestRoute = async () => {
    if (!vpnForm.ip.trim()) {
      onNotify("Nhập IP LAN thiết bị từ xa trước khi kiểm tra");
      return;
    }
    const ok = await api.testTcpRoute(vpnForm.ip.trim(), vpnForm.rtspPort);
    const msg = ok
      ? `✅ Kết nối TCP ${vpnForm.ip}:${vpnForm.rtspPort} thành công!`
      : `❌ Không thể chạm tới ${vpnForm.ip}:${vpnForm.rtspPort}. Kiểm tra lại tuyến VPN / Firewall.`;
    setRouteMsg(msg);
    onNotify(msg);
  };

  const handleSaveVpnCam = async () => {
    if (!vpnForm.name.trim() || !vpnForm.ip.trim()) {
      onNotify("Vui lòng nhập Tên camera và IP LAN thiết bị");
      return;
    }
    const siteName = sites.find((s) => s.id === vpnForm.siteId)?.name;
    await api.saveCamera({
      id: "",
      name: vpnForm.name.trim(),
      brand: vpnForm.brand,
      model: `${vpnForm.vpnType} Remote`,
      ip: vpnForm.ip.trim(),
      port: vpnForm.rtspPort,
      onvif_port: vpnForm.onvifPort,
      username: vpnForm.username,
      password: vpnForm.password,
      main_rtsp: "",
      sub_rtsp: "",
      use_tcp: true,
      stream_profile: "sub",
      group_name: siteName ? `${siteName} (${vpnForm.vpnType})` : `${vpnForm.vpnType} (${vpnForm.subnet})`,
      nvr_id: null,
      channel: 1,
      recording_mode: "off",
      ai_enabled: false,
      status: "unknown",
      serial: "",
      mac: "",
      role: "normal",
      created_at: "",
    });
    onRefresh();
    onNotify(`Đã lưu camera từ xa "${vpnForm.name}" vào danh mục`);
  };

  const handleSaveWebApp = async () => {
    try {
      const st = await api.saveAndApplyWebappConfig(webCfg);
      setWebStatus(st);
      api.getWebappConfig().then(setWebCfg).catch(() => {});
      onNotify(
        st.running
          ? st.lan_access
            ? `Web App đang chạy tại ${st.urls[0] || `http://127.0.0.1:${st.port}`}`
            : `Web App chỉ chạy trên máy này tại http://127.0.0.1:${st.port}. Đặt mã PIN để mở truy cập LAN/tunnel.`
          : "Đã tắt máy chủ Web App"
      );
    } catch (e) {
      onNotify(`Lỗi máy chủ Web App: ${e}`);
    }
  };

  const handleGenerateMcpToken = () => {
    const bytes = new Uint8Array(32);
    window.crypto.getRandomValues(bytes);
    const hex = Array.from(bytes)
      .map((b) => b.toString(16).padStart(2, "0"))
      .join("");
    const token = `cctv_${hex}`;
    setMcp((prev) => ({ ...prev, bearer_token: token }));
    setShowMcpToken(true);
    onNotify("Đã tạo mới Bearer Token bảo mật (nhấn Lưu cấu hình MCP để áp dụng)");
  };

  const handleSaveMcp = async () => {
    try {
      const running = await api.saveAndApplyMcpConfig(mcp);
      onRefresh();
      onNotify(
        running
          ? `MCP Server đang chạy tại ${mcpEndpoint}`
          : "Đã tắt MCP Server và lưu cấu hình"
      );
    } catch (e) {
      onNotify(`Lỗi khởi động MCP Server: ${e}`);
    }
  };

  const mcpEndpoint = `http://${mcp.host}:${mcp.port}/mcp`;
  const mcpClientJson = JSON.stringify(
    {
      mcpServers: {
        "camera-ai-local": {
          url: mcpEndpoint,
          headers: {
            Authorization: `Bearer ${mcp.bearer_token}`,
          },
        },
      },
    },
    null,
    2
  );

  const imou = accounts.imou;
  const hik = accounts.hik_connect;
  const dmss = accounts.dmss;
  const ezviz = accounts.ezviz;
  const xiaomi = accounts.xiaomi;

  return (
    <div className="h-full flex flex-col gap-3 p-4 overflow-y-auto text-xs">
      {/* 1. Top Header Bar */}
      <div className="glass-card p-4 flex flex-wrap items-center justify-between gap-3">
        <div>
          <h2 className="text-sm font-bold text-slate-800 dark:text-slate-100">
            MCP & VPN Camera từ xa
          </h2>
          <p className="text-xs text-slate-500 dark:text-slate-400">
            Chẩn đoán Tailscale / WireGuard, liên kết IMOU MCP & Cloud đa hãng (Hik-Connect, DMSS, EZVIZ, Xiaomi), kiểm tra tuyến TCP và quản trị MCP Server.
          </p>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <button
            onClick={() => guideRef.current?.scrollIntoView({ behavior: "smooth" })}
            className="btn-secondary"
          >
            Hướng dẫn VPN <ExternalLink className="w-3 h-3" />
          </button>
          <button
            onClick={() => api.openWindowsVpnSettings().catch((e) => onNotify(String(e)))}
            className="btn-secondary"
          >
            Mở Cài đặt VPN Windows
          </button>
          <button
            onClick={() => runVpnDiagnose(false)}
            disabled={diagLoading}
            className="btn-primary"
          >
            <RefreshCw className={`w-3.5 h-3.5 ${diagLoading ? "animate-spin" : ""}`} />
            Chẩn đoán lại VPN
          </button>
        </div>
      </div>

      {/* 1.5 Web App / Mobile PWA Server Card */}
      <div className="glass-card p-4 space-y-3 border-blue-200/80 dark:border-blue-800/70">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div>
            <h3 className="text-sm font-bold text-slate-800 dark:text-slate-100 flex items-center gap-2">
              <Globe className="w-4 h-4 text-blue-600" />
              Xem Camera qua Web App &amp; Điện thoại (Mobile PWA LAN / VPN)
              <span
                className={`px-2.5 py-0.5 rounded-full text-[10px] font-bold border ${
                  webStatus?.running
                    ? "bg-emerald-50 dark:bg-emerald-950/60 border-emerald-300 text-emerald-700 dark:text-emerald-300"
                    : "glass-pill text-slate-500"
                }`}
              >
                {webStatus?.running
                  ? webStatus.lan_access
                    ? `Đang chạy LAN :${webStatus.port} ●`
                    : `Chỉ máy này :${webStatus.port} ●`
                  : "Đang tắt"}
              </span>
            </h3>
            <p className="text-[11px] text-slate-500 dark:text-slate-400 mt-0.5">
              Mặc định tắt. Khi bật mà chưa đặt mã PIN, Web App chỉ mở trên máy này; đặt PIN Admin hoặc Viewer để điện thoại cùng mạng LAN / Tailscale VPN truy cập được.
            </p>
          </div>
          <label className="flex items-center gap-2 font-bold text-blue-600 cursor-pointer">
            <input
              type="checkbox"
              checked={webCfg.enabled}
              onChange={(e) => setWebCfg({ ...webCfg, enabled: e.target.checked })}
              className="accent-blue-600"
            />
            Bật Web App Server
          </label>
        </div>

        <div className="grid grid-cols-1 md:grid-cols-12 gap-3 items-end">
          <div className="md:col-span-3 min-w-0 space-y-1">
            <label className="block text-slate-500 font-medium">Địa chỉ truy cập Web App</label>
            <div className="flex flex-wrap gap-1.5">
              {(webStatus?.urls?.length ? webStatus.urls : [`http://127.0.0.1:${webCfg.port}`]).map((u) => (
                <div
                  key={u}
                  className="flex items-center gap-1.5 px-2.5 py-1.5 rounded-xl bg-blue-50/80 dark:bg-blue-950/50 border border-blue-200 dark:border-blue-800 font-mono text-[11px] text-blue-700 dark:text-blue-300"
                >
                  <span>{u}</span>
                  <button
                    onClick={() => {
                      navigator.clipboard.writeText(u);
                      onNotify(`Đã sao chép ${u}`);
                    }}
                    title="Sao chép link"
                    className="hover:text-blue-900 dark:hover:text-white"
                  >
                    <Copy className="w-3 h-3" />
                  </button>
                  <button
                    onClick={() => api.openUrlInBrowser(u).catch((e) => onNotify(String(e)))}
                    title="Mở trên trình duyệt"
                    className="hover:text-blue-900 dark:hover:text-white"
                  >
                    <ExternalLink className="w-3 h-3" />
                  </button>
                </div>
              ))}
            </div>
          </div>

          <div className="md:col-span-1 min-w-0">
            <label className="block text-slate-500 mb-1">Cổng</label>
            <input
              type="number"
              value={webCfg.port}
              onChange={(e) => setWebCfg({ ...webCfg, port: Number(e.target.value) || 8088 })}
              className="input-base font-mono"
            />
          </div>

          <div className="md:col-span-2">
            <label className="block text-slate-500 mb-1">PIN Admin (mở LAN)</label>
            <input
              type="password"
              value={webCfg.pin}
              onChange={(e) => setWebCfg({ ...webCfg, pin: e.target.value })}
              placeholder={webCfg.pin_set ? "Đã đặt PIN — để trống để giữ nguyên" : "Bắt buộc để mở LAN"}
              className="input-base"
            />
            {webCfg.pin_set && (
              <label className="flex items-center gap-1.5 mt-1 text-[11px] text-slate-500">
                <input
                  type="checkbox"
                  checked={!!webCfg.clear_pin}
                  onChange={(e) => setWebCfg({ ...webCfg, clear_pin: e.target.checked })}
                  className="accent-red-600"
                />
                Xoá PIN Admin khi lưu
              </label>
            )}
          </div>

          <div className="md:col-span-2">
            <label className="block text-slate-500 mb-1">PIN Viewer</label>
            <input
              type="password"
              value={webCfg.viewer_pin || ""}
              onChange={(e) => setWebCfg({ ...webCfg, viewer_pin: e.target.value })}
              placeholder={webCfg.viewer_pin_set ? "Đã đặt PIN — để trống để giữ nguyên" : "Chỉ xem"}
              className="input-base"
            />
            {webCfg.viewer_pin_set && (
              <label className="flex items-center gap-1.5 mt-1 text-[11px] text-slate-500">
                <input
                  type="checkbox"
                  checked={!!webCfg.clear_viewer_pin}
                  onChange={(e) => setWebCfg({ ...webCfg, clear_viewer_pin: e.target.checked })}
                  className="accent-red-600"
                />
                Xoá PIN Viewer khi lưu
              </label>
            )}
          </div>

          <div className="md:col-span-4 min-w-0 flex flex-wrap items-center justify-end gap-2">
            <label className="flex items-center gap-1.5 mr-auto md:mr-0">
              <input
                type="checkbox"
                checked={webCfg.allow_ptz}
                onChange={(e) => setWebCfg({ ...webCfg, allow_ptz: e.target.checked })}
                className="accent-blue-600"
              />
              Cho phép PTZ
            </label>
            <button onClick={handleSaveWebApp} className="btn-primary">
              <Save className="w-3.5 h-3.5" />
              Lưu &amp; Áp dụng
            </button>
            <button
              onClick={() => {
                const url = webStatus?.urls?.[0] || `http://127.0.0.1:${webCfg.port}`;
                api.openUrlInBrowser(url).catch((e) => onNotify(String(e)));
              }}
              disabled={!webStatus?.running}
              className="btn-secondary"
            >
              <ExternalLink className="w-3.5 h-3.5" />
              Mở Web App
            </button>
          </div>
        </div>
        {webCfg.enabled && !webCfg.pin.trim() && !(webCfg.viewer_pin || "").trim() && !webCfg.pin_set && !webCfg.viewer_pin_set && (
          <p className="text-[11px] font-medium text-amber-700 dark:text-amber-300 bg-amber-50 dark:bg-amber-950/40 border border-amber-200 dark:border-amber-800 rounded-xl px-3 py-2">
            Chưa có mã PIN: sau khi lưu, Web App chỉ truy cập được tại 127.0.0.1 trên máy này. Điện thoại, thiết bị LAN và tunnel sẽ bị chặn cho tới khi bạn đặt PIN.
          </p>
        )}
      </div>

      {/* 2. Cloud Quota Optimizer: Token Cache · Batching SWR · Webhook Receiver */}
      <div className="glass-card p-4 space-y-3 border-emerald-200/80 dark:border-emerald-900/60">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div>
            <h3 className="font-bold text-slate-800 dark:text-slate-100 flex items-center gap-2">
              <ShieldCheck className="w-4 h-4 text-emerald-600" />
              Tối ưu Quota Cloud (Token Cache · Batching SWR 60s · Webhook Push)
            </h3>
            <p className="text-[11px] text-slate-500 dark:text-slate-400 mt-0.5">
              Tự động cache Token 3–7 ngày (Single-Flight chống gọi trùng), cache link HLS 4 giờ, gom lô danh sách thiết bị và nhận Webhook sự kiện không tốn quota polling.
            </p>
          </div>
          <div className="flex flex-wrap items-center gap-1.5">
            <button onClick={refreshQuota} className="btn-secondary py-1 px-2.5">
              <RefreshCw className="w-3 h-3" />
              Cập nhật số liệu
            </button>
            <button
              onClick={async () => {
                const st = await api.clearCloudCaches().catch(() => null);
                if (st) setQuotaStats(st);
                onNotify("Đã xóa toàn bộ bộ nhớ đệm Token / HLS / Thiết bị");
              }}
              className="btn-secondary py-1 px-2.5"
            >
              <Trash2 className="w-3 h-3" />
              Xóa Cache
            </button>
          </div>
        </div>

        {/* Live Quota Counters */}
        <div className="grid grid-cols-2 sm:grid-cols-3 lg:grid-cols-6 gap-2 text-[11px]">
          <div className="p-2.5 rounded-xl bg-slate-50 dark:bg-slate-800/70 border border-slate-200/70 dark:border-slate-700">
            <div className="text-slate-400">API Calls hôm nay</div>
            <div className="text-sm font-bold text-slate-800 dark:text-slate-100 mt-0.5 tabular-nums">
              {quotaStats?.api_calls_today ?? 0}
            </div>
          </div>
          <div className="p-2.5 rounded-xl bg-emerald-50/70 dark:bg-emerald-950/40 border border-emerald-200/70 dark:border-emerald-800">
            <div className="text-emerald-700 dark:text-emerald-300">Cache Hits (Tiết kiệm)</div>
            <div className="text-sm font-bold text-emerald-700 dark:text-emerald-300 mt-0.5 tabular-nums">
              {quotaStats?.cache_hits_today ?? 0}
              {quotaStats && quotaStats.api_calls_today + quotaStats.cache_hits_today > 0
                ? ` (${Math.round(
                    (quotaStats.cache_hits_today * 100) /
                      (quotaStats.api_calls_today + quotaStats.cache_hits_today)
                  )}%)`
                : ""}
            </div>
          </div>
          <div className="p-2.5 rounded-xl bg-slate-50 dark:bg-slate-800/70 border border-slate-200/70 dark:border-slate-700">
            <div className="text-slate-400">Token đang cache</div>
            <div className="text-sm font-bold text-blue-600 dark:text-blue-400 mt-0.5 tabular-nums">
              {quotaStats?.active_tokens ?? 0}
            </div>
          </div>
          <div className="p-2.5 rounded-xl bg-slate-50 dark:bg-slate-800/70 border border-slate-200/70 dark:border-slate-700">
            <div className="text-slate-400">Link HLS cache (4h)</div>
            <div className="text-sm font-bold text-indigo-600 dark:text-indigo-400 mt-0.5 tabular-nums">
              {quotaStats?.cached_hls_streams ?? 0}
            </div>
          </div>
          <div className="p-2.5 rounded-xl bg-slate-50 dark:bg-slate-800/70 border border-slate-200/70 dark:border-slate-700">
            <div className="text-slate-400">Webhook đã nhận</div>
            <div className="text-sm font-bold text-emerald-600 dark:text-emerald-400 mt-0.5 tabular-nums">
              {quotaStats?.webhook_events_today ?? 0}
            </div>
          </div>
          <div className="p-2.5 rounded-xl bg-slate-50 dark:bg-slate-800/70 border border-slate-200/70 dark:border-slate-700">
            <div className="text-slate-400">Trùng lặp đã lọc</div>
            <div className="text-sm font-bold text-amber-600 dark:text-amber-400 mt-0.5 tabular-nums">
              {quotaStats?.webhook_dedup_dropped ?? 0}
            </div>
          </div>
        </div>

        {/* Webhook Receiver Settings */}
        <div className="grid grid-cols-1 lg:grid-cols-12 gap-2.5 items-end pt-2 border-t border-slate-200/70 dark:border-slate-800">
          <div className="lg:col-span-4 space-y-1">
            <label className="block text-[11px] font-semibold text-slate-500">
              Public HTTPS Tunnel (Cloudflare Tunnel / Tailscale Funnel)
            </label>
            <input
              value={webhookCfg.tunnel_url}
              onChange={(e) => setWebhookCfg({ ...webhookCfg, tunnel_url: e.target.value })}
              placeholder="https://cctv.yourdomain.com (để trống dùng localhost)"
              className="input-base font-mono text-[11px]"
            />
          </div>
          <div className="lg:col-span-3 space-y-1">
            <label className="block text-[11px] font-semibold text-slate-500">
              Webhook Secret (Header X-Webhook-Secret)
            </label>
            <div className="flex gap-1">
              <input
                value={webhookCfg.secret}
                onChange={(e) => setWebhookCfg({ ...webhookCfg, secret: e.target.value })}
                placeholder="Bắt buộc để nhận webhook"
                className="input-base font-mono text-[11px]"
              />
              <button
                type="button"
                onClick={() => {
                  const arr = new Uint8Array(12);
                  crypto.getRandomValues(arr);
                  const sec = Array.from(arr, (b) => b.toString(16).padStart(2, "0")).join("");
                  setWebhookCfg({ ...webhookCfg, secret: sec });
                }}
                title="Tạo Secret ngẫu nhiên"
                className="btn-secondary px-2 shrink-0"
              >
                <KeyRound className="w-3.5 h-3.5" />
              </button>
            </div>
          </div>
          <div className="lg:col-span-5 flex flex-wrap items-center justify-end gap-1.5">
            <label className="flex items-center gap-1.5 mr-auto text-[11px] font-semibold">
              <input
                type="checkbox"
                checked={webhookCfg.enabled}
                onChange={(e) => setWebhookCfg({ ...webhookCfg, enabled: e.target.checked })}
                className="accent-blue-600"
              />
              Nhận Webhook
            </label>
            <button
              onClick={async () => {
                await api.saveWebhookConfig(webhookCfg).catch((e) => onNotify(String(e)));
                onNotify("Đã lưu cấu hình Webhook Receiver");
              }}
              className="btn-primary py-1.5 px-2.5"
            >
              <Save className="w-3 h-3" />
              Lưu Webhook
            </button>
            <button
              onClick={async () => {
                try {
                  await api.simulateTestWebhook("imou", "demo_dedup_01");
                  await api.simulateTestWebhook("imou", "demo_dedup_01");
                  refreshQuota();
                  onNotify("Đã thử Webhook IMOU (2 gói giống nhau → nhận 1, lọc trùng 1, 0 tốn quota!)");
                } catch (e) {
                  onNotify(String(e));
                }
              }}
              className="btn-secondary py-1.5 px-2.5"
            >
              Thử Webhook + Lọc trùng
            </button>
          </div>
        </div>

        {/* Ready-to-copy Webhook Endpoints */}
        <div className="flex flex-wrap gap-1.5 text-[10px]">
          {(["imou", "ezviz", "hik"] as const).map((prov) => {
            const base = (
              webhookCfg.tunnel_url.trim() || `http://127.0.0.1:${webCfg.port}`
            ).replace(/\/+$/, "");
            const fullUrl = `${base}/api/webhooks/${prov}${
              webhookCfg.secret.trim() ? `?secret=${webhookCfg.secret.trim()}` : ""
            }`;
            return (
              <button
                key={prov}
                type="button"
                onClick={() => {
                  navigator.clipboard.writeText(fullUrl);
                  onNotify(`Đã sao chép Webhook ${prov.toUpperCase()}: ${fullUrl}`);
                }}
                className="flex items-center gap-1.5 px-2.5 py-1 rounded-lg bg-slate-100 dark:bg-slate-800 border border-slate-200 dark:border-slate-700 font-mono text-slate-700 dark:text-slate-300 hover:border-blue-400 transition"
                title="Bấm để sao chép URL dán vào cổng nhà phát triển hãng"
              >
                <span className="font-bold uppercase text-blue-600 dark:text-blue-400">{prov}:</span>
                <span className="truncate max-w-[260px]">{fullUrl}</span>
                <Copy className="w-3 h-3 shrink-0" />
              </button>
            );
          })}
        </div>

        {quotaStats && quotaStats.recent_webhooks.length > 0 && (
          <div className="max-h-24 overflow-y-auto space-y-1 p-2 rounded-xl bg-slate-50 dark:bg-slate-800/60 border border-slate-200/70 dark:border-slate-700 text-[11px]">
            {quotaStats.recent_webhooks.slice(0, 5).map((ev) => (
              <div key={`${ev.id}_${ev.received_at}`} className="flex items-center justify-between gap-2">
                <span className="truncate text-slate-700 dark:text-slate-200">
                  <b className="text-blue-600 dark:text-blue-400">[{ev.provider}]</b> {ev.summary}
                </span>
                <span className="text-[10px] text-slate-400 shrink-0 tabular-nums">{ev.received_at}</span>
              </div>
            ))}
          </div>
        )}
      </div>

      {/* 3. 6-Card Grid (3 cols x 2 rows) */}
      <div className="grid grid-cols-1 lg:grid-cols-2 xl:grid-cols-3 gap-3">
        {/* Card 1: IMOU Cloud & MCP */}
        <div className="glass-card p-4 flex flex-col justify-between gap-3">
          <div className="space-y-2.5">
            <div className="flex items-center justify-between">
              <h3 className="font-bold text-slate-800 dark:text-slate-100">IMOU Cloud & MCP</h3>
              <span
                className={`px-2.5 py-0.5 rounded-full text-[10px] font-semibold border ${
                  imou.connected
                    ? "bg-emerald-50 dark:bg-emerald-950/60 border-emerald-300 text-emerald-700 dark:text-emerald-300"
                    : "glass-pill text-slate-500"
                }`}
              >
                {imou.connected ? "Đã liên kết" : "DPAPI chờ"}
              </span>
            </div>

            <select
              value={imou.region}
              onChange={(e) => updateAcc("imou", { region: e.target.value })}
              className="input-base"
            >
              <option value="openapi-sg.easy4ip.com">Đông Á / Việt Nam (openapi-sg.easy4ip.com)</option>
              <option value="openapi-fk.easy4ip.com">Châu Âu (openapi-fk.easy4ip.com)</option>
              <option value="openapi-or.easy4ip.com">Châu Mỹ (openapi-or.easy4ip.com)</option>
            </select>

            <select
              value={imou.auth_mode}
              onChange={(e) => updateAcc("imou", { auth_mode: e.target.value })}
              className="input-base"
            >
              <option value="openapi">IMOU OpenAPI (AppId + AppSecret — Khuyên dùng)</option>
              <option value="oauth_mcp">IMOU Life OAuth MCP</option>
            </select>

            <div className="grid grid-cols-2 gap-2">
              <input
                value={imou.account}
                onChange={(e) => updateAcc("imou", { account: e.target.value })}
                placeholder="AppId (open.imoulife.com)"
                className="input-base"
              />
              <input
                type="password"
                value={imou.secret}
                onChange={(e) => updateAcc("imou", { secret: e.target.value })}
                placeholder="AppSecret"
                className="input-base"
              />
            </div>

            <div className="text-[11px] text-slate-500 dark:text-slate-400 min-h-[16px]">
              {imou.status_text}
            </div>

            {imou.synced_devices.length > 0 && (
              <div className="max-h-28 overflow-y-auto space-y-1.5 p-2 rounded-xl bg-slate-50 dark:bg-slate-800/70 border border-slate-200 dark:border-slate-700">
                {imou.synced_devices.map((d) => (
                  <div key={d.device_id} className="flex items-center justify-between gap-1.5 text-[11px]">
                    <div className="min-w-0">
                      <div className="font-semibold truncate">{d.name}</div>
                      <div className="text-[10px] text-slate-400 font-mono truncate">
                        {d.device_id} ·{" "}
                        <span className={d.status === "online" ? "text-emerald-600" : "text-slate-400"}>
                          {d.status}
                        </span>
                      </div>
                    </div>
                    <button
                      onClick={() => handleAddEasy4ipLive("imou", "IMOU", d)}
                      disabled={addingCloudDev === d.device_id}
                      className="btn-primary py-1 px-2 text-[10px] shrink-0"
                    >
                      {addingCloudDev === d.device_id ? "Đang tạo..." : "+ Xem Online"}
                    </button>
                  </div>
                ))}
              </div>
            )}

            {bindForms.imou?.open && (
              <div className="p-2.5 rounded-xl bg-blue-50/70 dark:bg-blue-950/40 border border-blue-200 dark:border-blue-800 space-y-2">
                <div className="text-[11px] font-semibold text-blue-700 dark:text-blue-300">
                  Gắn camera vào IMOU Open Platform (bindDevice)
                </div>
                <div className="grid grid-cols-2 gap-1.5">
                  <input
                    value={bindForms.imou.serial}
                    onChange={(e) =>
                      setBindForms((p) => ({ ...p, imou: { ...p.imou, serial: e.target.value } }))
                    }
                    placeholder="Serial (VD: 8G08CD...)"
                    className="input-base py-1 text-[11px]"
                  />
                  <input
                    value={bindForms.imou.code}
                    onChange={(e) =>
                      setBindForms((p) => ({ ...p, imou: { ...p.imou, code: e.target.value } }))
                    }
                    placeholder="Safety Code (tem cam)"
                    className="input-base py-1 text-[11px]"
                  />
                </div>
                <div className="flex justify-end gap-1.5">
                  <button
                    onClick={() =>
                      setBindForms((p) => ({ ...p, imou: { ...p.imou, open: false } }))
                    }
                    className="btn-secondary py-1 px-2 text-[11px]"
                  >
                    Hủy
                  </button>
                  <button
                    onClick={() => handleBindEasy4ip("imou", "IMOU")}
                    disabled={busyProvider === "imou"}
                    className="btn-primary py-1 px-2.5 text-[11px]"
                  >
                    Xác nhận gắn
                  </button>
                </div>
              </div>
            )}
          </div>

          <div className="flex flex-wrap gap-1.5 pt-1">
            <button
              onClick={() => handleConnectEasy4ip("imou", "IMOU")}
              disabled={busyProvider === "imou"}
              className="btn-primary py-1.5 px-2.5"
            >
              {busyProvider === "imou" ? "Đang xử lý..." : "Kết nối OpenAPI"}
            </button>
            <button
              onClick={() => handleSyncEasy4ip("imou", "IMOU")}
              disabled={busyProvider === "imou"}
              className="btn-secondary py-1.5 px-2.5"
            >
              Đồng bộ thiết bị
            </button>
            <button
              onClick={() =>
                setBindForms((p) => ({
                  ...p,
                  imou: { ...p.imou, open: !p.imou.open },
                }))
              }
              disabled={!imou.connected}
              className="btn-secondary py-1.5 px-2.5"
            >
              + Gắn camera
            </button>
            <button
              onClick={() => handleCloudDisconnect("imou", "IMOU Cloud")}
              className="btn-danger py-1.5 px-2.5"
            >
              Ngắt liên kết
            </button>
            <button
              onClick={() => jumpToRemoteRtsp("IMOU")}
              className="btn-secondary py-1.5 px-2.5"
            >
              + RTSP LAN/VPN
            </button>
          </div>
        </div>

        {/* Card 2: Hik-Connect / HikCentral OpenAPI */}
        <div className="glass-card p-4 flex flex-col justify-between gap-3">
          <div className="space-y-2.5">
            <div className="flex items-center justify-between">
              <h3 className="font-bold text-slate-800 dark:text-slate-100">Hik-Connect / HikCentral</h3>
              <span
                className={`px-2.5 py-0.5 rounded-full text-[10px] font-semibold border ${
                  hik.connected
                    ? "bg-emerald-50 dark:bg-emerald-950/60 border-emerald-300 text-emerald-700 dark:text-emerald-300"
                    : "glass-pill text-slate-500"
                }`}
              >
                {hik.connected ? "Đã liên kết" : "Chưa liên kết"}
              </span>
            </div>

            <select
              value={hik.region}
              onChange={(e) => updateAcc("hik_connect", { region: e.target.value })}
              className="input-base"
            >
              <option value="isgp.hikcentralconnect.com">Châu Á / VN (isgp.hikcentralconnect.com)</option>
              <option value="ieu.hikcentralconnect.com">Châu Âu (ieu.hikcentralconnect.com)</option>
              <option value="ius.hikcentralconnect.com">Châu Mỹ (ius.hikcentralconnect.com)</option>
            </select>

            <div className="grid grid-cols-2 gap-2">
              <input
                value={hik.account}
                onChange={(e) => updateAcc("hik_connect", { account: e.target.value })}
                placeholder="AppKey (HikCentral OpenAPI)"
                className="input-base"
              />
              <input
                type="password"
                value={hik.secret}
                onChange={(e) => updateAcc("hik_connect", { secret: e.target.value })}
                placeholder="SecretKey"
                className="input-base"
              />
            </div>

            <div className="text-[11px] text-slate-500 dark:text-slate-400">{hik.status_text}</div>

            {hik.synced_devices.length > 0 && (
              <div className="max-h-28 overflow-y-auto space-y-1.5 p-2 rounded-xl bg-slate-50 dark:bg-slate-800/70 border border-slate-200 dark:border-slate-700">
                {hik.synced_devices.map((d) => (
                  <div key={d.device_id} className="flex items-center justify-between gap-1.5 text-[11px]">
                    <div className="min-w-0">
                      <div className="font-semibold truncate">{d.name}</div>
                      <div className="text-[10px] text-slate-400 font-mono truncate">
                        {d.device_id} ·{" "}
                        <span className={d.status === "online" ? "text-emerald-600" : "text-slate-400"}>
                          {d.status}
                        </span>
                      </div>
                    </div>
                    <button
                      onClick={() => handleAddHikLive(d)}
                      disabled={addingCloudDev === d.device_id}
                      className="btn-primary py-1 px-2 text-[10px] shrink-0"
                    >
                      {addingCloudDev === d.device_id ? "Đang tạo..." : "+ Xem Online"}
                    </button>
                  </div>
                ))}
              </div>
            )}
          </div>

          <div className="flex flex-wrap gap-1.5 pt-1">
            <button
              onClick={handleConnectHik}
              disabled={busyProvider === "hik_connect"}
              className="btn-primary py-1.5 px-2.5"
            >
              {busyProvider === "hik_connect" ? "Đang xử lý..." : "Kết nối OpenAPI"}
            </button>
            <button
              onClick={handleSyncHik}
              disabled={busyProvider === "hik_connect"}
              className="btn-secondary py-1.5 px-2.5"
            >
              Đồng bộ thiết bị
            </button>
            <button
              onClick={() => handleCloudDisconnect("hik_connect", "Hik-Connect")}
              className="btn-danger py-1.5 px-2.5"
            >
              Ngắt liên kết
            </button>
            <button
              onClick={() => jumpToRemoteRtsp("Hikvision")}
              className="btn-secondary py-1.5 px-2.5"
            >
              + RTSP / DDNS
            </button>
          </div>
        </div>

        {/* Card 3: Tài khoản DMSS / Dahua OpenAPI */}
        <div className="glass-card p-4 flex flex-col justify-between gap-3">
          <div className="space-y-2.5">
            <div className="flex items-center justify-between">
              <h3 className="font-bold text-slate-800 dark:text-slate-100">DMSS / Dahua Cloud</h3>
              <span
                className={`px-2.5 py-0.5 rounded-full text-[10px] font-semibold border ${
                  dmss.connected
                    ? "bg-emerald-50 dark:bg-emerald-950/60 border-emerald-300 text-emerald-700 dark:text-emerald-300"
                    : "glass-pill text-slate-500"
                }`}
              >
                {dmss.connected ? "Đã liên kết" : "Chưa liên kết"}
              </span>
            </div>

            <select
              value={dmss.region}
              onChange={(e) => updateAcc("dmss", { region: e.target.value })}
              className="input-base"
            >
              <option value="openapi-sg.easy4ip.com">Châu Á / Việt Nam (openapi-sg.easy4ip.com)</option>
              <option value="openapi-fk.easy4ip.com">Châu Âu (openapi-fk.easy4ip.com)</option>
              <option value="openapi-or.easy4ip.com">Châu Mỹ (openapi-or.easy4ip.com)</option>
            </select>

            <div className="grid grid-cols-2 gap-2">
              <input
                value={dmss.account}
                onChange={(e) => updateAcc("dmss", { account: e.target.value })}
                placeholder="AppId (Dahua / Easy4IP)"
                className="input-base"
              />
              <input
                type="password"
                value={dmss.secret}
                onChange={(e) => updateAcc("dmss", { secret: e.target.value })}
                placeholder="AppSecret"
                className="input-base"
              />
            </div>

            <div className="text-[11px] text-slate-500 dark:text-slate-400">{dmss.status_text}</div>

            {dmss.synced_devices.length > 0 && (
              <div className="max-h-28 overflow-y-auto space-y-1.5 p-2 rounded-xl bg-slate-50 dark:bg-slate-800/70 border border-slate-200 dark:border-slate-700">
                {dmss.synced_devices.map((d) => (
                  <div key={d.device_id} className="flex items-center justify-between gap-1.5 text-[11px]">
                    <div className="min-w-0">
                      <div className="font-semibold truncate">{d.name}</div>
                      <div className="text-[10px] text-slate-400 font-mono truncate">
                        {d.device_id} ·{" "}
                        <span className={d.status === "online" ? "text-emerald-600" : "text-slate-400"}>
                          {d.status}
                        </span>
                      </div>
                    </div>
                    <button
                      onClick={() => handleAddEasy4ipLive("dmss", "Dahua", d)}
                      disabled={addingCloudDev === d.device_id}
                      className="btn-primary py-1 px-2 text-[10px] shrink-0"
                    >
                      {addingCloudDev === d.device_id ? "Đang tạo..." : "+ Xem Online"}
                    </button>
                  </div>
                ))}
              </div>
            )}

            {bindForms.dmss?.open && (
              <div className="p-2.5 rounded-xl bg-blue-50/70 dark:bg-blue-950/40 border border-blue-200 dark:border-blue-800 space-y-2">
                <div className="text-[11px] font-semibold text-blue-700 dark:text-blue-300">
                  Gắn camera Dahua / KBVision bằng Serial &amp; Safety Code
                </div>
                <div className="grid grid-cols-2 gap-1.5">
                  <input
                    value={bindForms.dmss.serial}
                    onChange={(e) =>
                      setBindForms((p) => ({ ...p, dmss: { ...p.dmss, serial: e.target.value } }))
                    }
                    placeholder="Serial Number"
                    className="input-base py-1 text-[11px]"
                  />
                  <input
                    value={bindForms.dmss.code}
                    onChange={(e) =>
                      setBindForms((p) => ({ ...p, dmss: { ...p.dmss, code: e.target.value } }))
                    }
                    placeholder="Safety Code"
                    className="input-base py-1 text-[11px]"
                  />
                </div>
                <div className="flex justify-end gap-1.5">
                  <button
                    onClick={() =>
                      setBindForms((p) => ({ ...p, dmss: { ...p.dmss, open: false } }))
                    }
                    className="btn-secondary py-1 px-2 text-[11px]"
                  >
                    Hủy
                  </button>
                  <button
                    onClick={() => handleBindEasy4ip("dmss", "DMSS / Dahua")}
                    disabled={busyProvider === "dmss"}
                    className="btn-primary py-1 px-2.5 text-[11px]"
                  >
                    Xác nhận gắn
                  </button>
                </div>
              </div>
            )}
          </div>

          <div className="flex flex-wrap gap-1.5 pt-1">
            <button
              onClick={() => handleConnectEasy4ip("dmss", "DMSS / Dahua")}
              disabled={busyProvider === "dmss"}
              className="btn-primary py-1.5 px-2.5"
            >
              {busyProvider === "dmss" ? "Đang xử lý..." : "Kết nối OpenAPI"}
            </button>
            <button
              onClick={() => handleSyncEasy4ip("dmss", "DMSS / Dahua")}
              disabled={busyProvider === "dmss"}
              className="btn-secondary py-1.5 px-2.5"
            >
              Đồng bộ thiết bị
            </button>
            <button
              onClick={() =>
                setBindForms((p) => ({ ...p, dmss: { ...p.dmss, open: !p.dmss.open } }))
              }
              disabled={!dmss.connected}
              className="btn-secondary py-1.5 px-2.5"
            >
              + Gắn camera
            </button>
            <button
              onClick={() => handleCloudDisconnect("dmss", "DMSS / Dahua")}
              className="btn-danger py-1.5 px-2.5"
            >
              Ngắt liên kết
            </button>
            <button
              onClick={() => jumpToRemoteRtsp("Dahua")}
              className="btn-secondary py-1.5 px-2.5"
            >
              + NVR/Cam Dahua
            </button>
          </div>
        </div>

        {/* Card 4: EZVIZ Cloud OpenAPI */}
        <div className="glass-card p-4 flex flex-col justify-between gap-3">
          <div className="space-y-2.5">
            <div className="flex items-center justify-between">
              <h3 className="font-bold text-slate-800 dark:text-slate-100">EZVIZ Cloud OpenAPI</h3>
              <span
                className={`px-2.5 py-0.5 rounded-full text-[10px] font-semibold border ${
                  ezviz.connected
                    ? "bg-emerald-50 dark:bg-emerald-950/60 border-emerald-300 text-emerald-700 dark:text-emerald-300"
                    : "glass-pill text-slate-500"
                }`}
              >
                {ezviz.connected ? "Đã liên kết" : "Chưa liên kết"}
              </span>
            </div>

            <select
              value={ezviz.region}
              onChange={(e) => updateAcc("ezviz", { region: e.target.value })}
              className="input-base"
            >
              <option value="isgpopen.ezvizlife.com">Đông Nam Á (isgpopen.ezvizlife.com)</option>
              <option value="ieuopen.ezvizlife.com">Châu Âu (ieuopen.ezvizlife.com)</option>
              <option value="iusopen.ezvizlife.com">Châu Mỹ (iusopen.ezvizlife.com)</option>
              <option value="open.ys7.com">Trung Quốc (open.ys7.com)</option>
            </select>

            <div className="grid grid-cols-2 gap-2">
              <input
                value={ezviz.account}
                onChange={(e) => updateAcc("ezviz", { account: e.target.value })}
                placeholder="AppKey (EZVIZ Open Platform)"
                className="input-base"
              />
              <input
                type="password"
                value={ezviz.secret}
                onChange={(e) => updateAcc("ezviz", { secret: e.target.value })}
                placeholder="AppSecret"
                className="input-base"
              />
            </div>

            <input
              value={ezviz.otp}
              onChange={(e) => updateAcc("ezviz", { otp: e.target.value })}
              placeholder="Verification Code giải mã video (nếu cam bật mã hóa)"
              className="input-base"
            />

            <div className="text-[11px] text-slate-500 dark:text-slate-400">{ezviz.status_text}</div>

            {ezviz.synced_devices.length > 0 && (
              <div className="max-h-28 overflow-y-auto space-y-1.5 p-2 rounded-xl bg-slate-50 dark:bg-slate-800/70 border border-slate-200 dark:border-slate-700">
                {ezviz.synced_devices.map((d) => (
                  <div key={d.device_id} className="flex items-center justify-between gap-1.5 text-[11px]">
                    <div className="min-w-0">
                      <div className="font-semibold truncate">{d.name}</div>
                      <div className="text-[10px] text-slate-400 font-mono truncate">
                        {d.device_id} ·{" "}
                        <span className={d.status === "online" ? "text-emerald-600" : "text-slate-400"}>
                          {d.status}
                        </span>
                      </div>
                    </div>
                    <button
                      onClick={() => handleAddEzvizLive(d)}
                      disabled={addingCloudDev === d.device_id}
                      className="btn-primary py-1 px-2 text-[10px] shrink-0"
                    >
                      {addingCloudDev === d.device_id ? "Đang tạo..." : "+ Xem Online"}
                    </button>
                  </div>
                ))}
              </div>
            )}

            {bindForms.ezviz?.open && (
              <div className="p-2.5 rounded-xl bg-blue-50/70 dark:bg-blue-950/40 border border-blue-200 dark:border-blue-800 space-y-2">
                <div className="text-[11px] font-semibold text-blue-700 dark:text-blue-300">
                  Gắn camera vào EZVIZ Open Platform (device/add)
                </div>
                <div className="grid grid-cols-2 gap-1.5">
                  <input
                    value={bindForms.ezviz.serial}
                    onChange={(e) =>
                      setBindForms((p) => ({ ...p, ezviz: { ...p.ezviz, serial: e.target.value } }))
                    }
                    placeholder="Device Serial (9 ký tự)"
                    className="input-base py-1 text-[11px]"
                  />
                  <input
                    value={bindForms.ezviz.code}
                    onChange={(e) =>
                      setBindForms((p) => ({ ...p, ezviz: { ...p.ezviz, code: e.target.value } }))
                    }
                    placeholder="Verification Code (6 ký tự)"
                    className="input-base py-1 text-[11px]"
                  />
                </div>
                <div className="flex justify-end gap-1.5">
                  <button
                    onClick={() =>
                      setBindForms((p) => ({ ...p, ezviz: { ...p.ezviz, open: false } }))
                    }
                    className="btn-secondary py-1 px-2 text-[11px]"
                  >
                    Hủy
                  </button>
                  <button
                    onClick={handleBindEzviz}
                    disabled={busyProvider === "ezviz"}
                    className="btn-primary py-1 px-2.5 text-[11px]"
                  >
                    Xác nhận gắn
                  </button>
                </div>
              </div>
            )}
          </div>

          <div className="flex flex-wrap gap-1.5 pt-1">
            <button
              onClick={handleConnectEzviz}
              disabled={busyProvider === "ezviz"}
              className="btn-primary py-1.5 px-2.5"
            >
              {busyProvider === "ezviz" ? "Đang xử lý..." : "Kết nối OpenAPI"}
            </button>
            <button
              onClick={handleSyncEzviz}
              disabled={busyProvider === "ezviz"}
              className="btn-secondary py-1.5 px-2.5"
            >
              Đồng bộ thiết bị
            </button>
            <button
              onClick={() =>
                setBindForms((p) => ({ ...p, ezviz: { ...p.ezviz, open: !p.ezviz.open } }))
              }
              disabled={!ezviz.connected}
              className="btn-secondary py-1.5 px-2.5"
            >
              + Gắn camera
            </button>
            <button
              onClick={() => handleCloudDisconnect("ezviz", "EZVIZ Cloud")}
              className="btn-danger py-1.5 px-2.5"
            >
              Ngắt liên kết
            </button>
            <button
              onClick={() => jumpToRemoteRtsp("EZVIZ")}
              className="btn-secondary py-1.5 px-2.5"
            >
              + VPN/RTSP
            </button>
          </div>
        </div>

        {/* Card 5: Xiaomi / Mi Home (go2rtc / RTSP LAN) */}
        <div className="glass-card p-4 flex flex-col justify-between gap-3">
          <div className="space-y-2.5">
            <div className="flex items-center justify-between">
              <h3 className="font-bold text-slate-800 dark:text-slate-100">
                Xiaomi / Mi Home (go2rtc / LAN)
              </h3>
              <span className="glass-pill px-2.5 py-0.5 text-[10px] font-semibold text-slate-500">
                go2rtc / RTSP
              </span>
            </div>

            <div className="text-[11px] text-slate-500 dark:text-slate-400 leading-relaxed">
              Xiaomi không cung cấp OpenAPI Cloud công khai cho ứng dụng thứ 3 (chỉ xác thực 2FA/Captcha trên Mi Home). Để xem camera Xiaomi trong CCTV Manager:
            </div>
            <ul className="text-[11px] text-slate-600 dark:text-slate-300 space-y-1 list-disc pl-4">
              <li>Bật RTSP / NAS hoặc dùng nguồn <code className="font-mono">xiaomi://</code> trong cấu hình <code className="font-mono">go2rtc</code>.</li>
              <li>Hoặc thêm trực tiếp qua IP LAN / Tailscale VPN bằng nút bên dưới.</li>
            </ul>
          </div>

          <div className="flex flex-wrap gap-1.5 pt-1">
            <button
              onClick={() => jumpToRemoteRtsp("Xiaomi")}
              className="btn-primary py-1.5 px-2.5"
            >
              + Thêm Xiaomi (RTSP / VPN)
            </button>
          </div>
        </div>

        {/* Card 6: Tailscale VPN */}
        <div className="glass-card p-4 flex flex-col justify-between gap-3">
          <div className="space-y-2.5">
            <div className="flex items-center justify-between">
              <h3 className="font-bold text-slate-800 dark:text-slate-100">Tailscale VPN</h3>
              <span
                className={`px-2.5 py-0.5 rounded-full text-[10px] font-bold border ${
                  vpnDiag?.tailscale_running
                    ? "bg-emerald-50 dark:bg-emerald-950/60 border-emerald-300 text-emerald-700 dark:text-emerald-300"
                    : "bg-amber-50 dark:bg-amber-950/60 border-amber-300 text-amber-700 dark:text-amber-300"
                }`}
              >
                {vpnDiag?.tailscale_running
                  ? "Đang chạy"
                  : vpnDiag?.tailscale_installed
                  ? "Chưa kết nối"
                  : "Chưa cài"}
              </span>
            </div>

            <div className="text-[11px] text-slate-500 dark:text-slate-400 whitespace-pre-wrap max-h-14 overflow-y-auto">
              {vpnDiag?.tailscale_status || "Đang kiểm tra Tailscale CLI..."}
            </div>

            <div className="p-2.5 rounded-xl bg-slate-50/90 dark:bg-slate-800/80 border border-slate-200/80 dark:border-slate-700 font-mono text-[10px] text-slate-600 dark:text-slate-300 leading-relaxed max-h-24 overflow-y-auto break-words">
              {vpnDiag?.route_table_v4 || "Đang đọc bảng định tuyến route print -4..."}
            </div>
          </div>

          <div className="flex flex-wrap gap-1.5 pt-1">
            <button onClick={() => runVpnDiagnose(false)} className="btn-secondary py-1.5 px-2.5">
              Làm mới
            </button>
            <button
              onClick={() => {
                navigator.clipboard.writeText(vpnDiag?.tailscale_status || "tailscale status");
                onNotify("Đã sao chép kết quả tailscale status");
              }}
              className="btn-secondary py-1.5 px-2.5"
            >
              Copy tailscale status
            </button>
            <button
              onClick={() => {
                navigator.clipboard.writeText(vpnDiag?.route_table_v4 || "route print -4");
                onNotify("Đã sao chép bảng định tuyến route print -4");
              }}
              className="btn-secondary py-1.5 px-2.5"
            >
              Copy route print -4
            </button>
          </div>
        </div>
      </div>

      {/* 3. WireGuard VPN + Native P2P SDK Row */}
      <div className="grid grid-cols-1 lg:grid-cols-12 gap-3">
        <div className="lg:col-span-4 glass-card p-4 flex flex-col justify-between gap-2.5">
          <div className="flex items-center justify-between">
            <h3 className="font-bold text-slate-800 dark:text-slate-100">WireGuard VPN</h3>
            <span
              className={`px-2.5 py-0.5 rounded-full text-[10px] font-semibold border ${
                vpnDiag?.wireguard_active
                  ? "bg-emerald-50 dark:bg-emerald-950/60 border-emerald-300 text-emerald-700 dark:text-emerald-300"
                  : "glass-pill text-slate-500"
              }`}
            >
              {vpnDiag?.wireguard_active ? "Đang hoạt động" : "Chờ tunnel"}
            </span>
          </div>
          <p className="text-[11px] text-slate-500 dark:text-slate-400">
            {vpnDiag?.wireguard_status || "Chưa phát hiện tunnel WireGuard/Wintun đang hoạt động."}
          </p>
          <div className="flex gap-2">
            <button onClick={() => runVpnDiagnose(false)} className="btn-secondary py-1.5">
              Làm mới
            </button>
            <button
              onClick={() => api.openWindowsVpnSettings().catch(() => {})}
              className="btn-secondary py-1.5"
            >
              Mở Cài đặt VPN
            </button>
          </div>
        </div>

        <div className="lg:col-span-8 glass-card p-4 flex flex-wrap items-center justify-between gap-3">
          <div className="space-y-1">
            <h3 className="font-bold text-slate-800 dark:text-slate-100 flex items-center gap-1.5">
              <ShieldCheck className="w-4 h-4 text-blue-600" />
              Trạng thái Native P2P SDK (Hikvision &amp; Dahua Windows x64)
            </h3>
            <p className="text-[11px] text-slate-500 dark:text-slate-400">
              Thư mục DLL: <code className="font-mono">{binaries?.sdk_dir || "resources/sdk"}</code>
            </p>
            <div className="flex flex-wrap gap-2 pt-1">
              <span
                className={`px-2.5 py-0.5 rounded-full text-[11px] font-semibold border ${
                  binaries?.hikvision_sdk_ready
                    ? "bg-emerald-50 dark:bg-emerald-950/60 border-emerald-300 text-emerald-700 dark:text-emerald-300"
                    : "bg-amber-50 dark:bg-amber-950/60 border-amber-300 text-amber-700 dark:text-amber-300"
                }`}
              >
                Hikvision HCNetSDK: {binaries?.hikvision_sdk_ready ? "Sẵn sàng" : "Chưa cài DLL"}
              </span>
              <span
                className={`px-2.5 py-0.5 rounded-full text-[11px] font-semibold border ${
                  binaries?.dahua_sdk_ready
                    ? "bg-emerald-50 dark:bg-emerald-950/60 border-emerald-300 text-emerald-700 dark:text-emerald-300"
                    : "bg-amber-50 dark:bg-amber-950/60 border-amber-300 text-amber-700 dark:text-amber-300"
                }`}
              >
                Dahua NetSDK: {binaries?.dahua_sdk_ready ? "Sẵn sàng" : "Chưa cài DLL"}
              </span>
            </div>
          </div>
          <div className="flex flex-wrap gap-2">
            <button onClick={() => api.openFolderInExplorer("sdk")} className="btn-secondary">
              <FolderOpen className="w-3.5 h-3.5" />
              Mở thư mục chép DLL
            </button>
            <button onClick={onRefresh} className="btn-secondary">
              <RefreshCw className="w-3.5 h-3.5" />
              Kiểm tra lại SDK
            </button>
          </div>
        </div>
      </div>

      {/* 4. Remote Sites + VPN Camera Form | Local MCP JSON-RPC Server */}
      <div ref={remoteFormRef} className="grid grid-cols-1 lg:grid-cols-12 gap-3">
        {/* Left: Remote Sites & Add Camera via VPN */}
        <div className="lg:col-span-6 glass-card p-4 space-y-3">
          <h3 className="font-bold text-slate-800 dark:text-slate-100 flex items-center gap-1.5">
            <Globe className="w-4 h-4 text-blue-600" />
            Địa điểm từ xa &amp; Thêm Camera qua VPN / DDNS
          </h3>

          {/* Quick Site Manager */}
          <div className="p-2.5 rounded-xl bg-slate-50 dark:bg-slate-800/70 border border-slate-200/80 dark:border-slate-700 space-y-2">
            <div className="flex gap-1.5">
              <input
                value={newSiteName}
                onChange={(e) => setNewSiteName(e.target.value)}
                placeholder="Tên địa điểm (VD: Kho B)"
                className="input-base flex-1 py-1.5"
              />
              <input
                value={newSiteSubnet}
                onChange={(e) => setNewSiteSubnet(e.target.value)}
                placeholder="192.168.10.0/24"
                className="input-base w-36 py-1.5 font-mono"
              />
              <button onClick={handleAddSite} className="btn-secondary py-1.5">
                <Plus className="w-3.5 h-3.5" />
                Thêm địa điểm
              </button>
            </div>
            {sites.length === 0 ? (
              <div className="text-[11px] text-slate-400 text-center py-1">
                Chưa có Địa điểm từ xa nào.
              </div>
            ) : (
              <div className="flex flex-wrap gap-1.5">
                {sites.map((s) => (
                  <span
                    key={s.id}
                    className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-full bg-white dark:bg-slate-700 border border-slate-200 dark:border-slate-600 text-[11px] font-medium"
                  >
                    {s.name} ({s.subnet})
                    <button
                      onClick={() => handleDeleteSite(s.id)}
                      className="text-rose-500 hover:text-rose-700"
                    >
                      <Trash2 className="w-3 h-3" />
                    </button>
                  </span>
                ))}
              </div>
            )}
          </div>

          <div className="grid grid-cols-2 gap-3">
            <div>
              <label className="block text-slate-500 mb-1">Loại VPN</label>
              <select
                value={vpnForm.vpnType}
                onChange={(e) => setVpnForm({ ...vpnForm, vpnType: e.target.value })}
                className="input-base"
              >
                <option value="Tailscale">Tailscale</option>
                <option value="WireGuard">WireGuard</option>
                <option value="DDNS">Tên miền DDNS</option>
              </select>
            </div>
            <div>
              <label className="block text-slate-500 mb-1">Địa điểm từ xa</label>
              <select
                value={vpnForm.siteId}
                onChange={(e) => {
                  const s = sites.find((x) => x.id === e.target.value);
                  setVpnForm({
                    ...vpnForm,
                    siteId: e.target.value,
                    subnet: s ? s.subnet : vpnForm.subnet,
                  });
                }}
                className="input-base"
              >
                <option value="">-- Chọn địa điểm --</option>
                {sites.map((s) => (
                  <option key={s.id} value={s.id}>
                    {s.name} ({s.subnet})
                  </option>
                ))}
              </select>
            </div>
            <div>
              <label className="block text-slate-500 mb-1">Tên camera *</label>
              <input
                value={vpnForm.name}
                onChange={(e) => setVpnForm({ ...vpnForm, name: e.target.value })}
                placeholder="VD: Cổng Kho B"
                className="input-base"
              />
            </div>
            <div>
              <label className="block text-slate-500 mb-1">IP LAN thiết bị *</label>
              <input
                value={vpnForm.ip}
                onChange={(e) => setVpnForm({ ...vpnForm, ip: e.target.value })}
                placeholder="192.168.10.50"
                className="input-base"
              />
            </div>
            <div>
              <label className="block text-slate-500 mb-1">Dải LAN từ xa</label>
              <input
                value={vpnForm.subnet}
                onChange={(e) => setVpnForm({ ...vpnForm, subnet: e.target.value })}
                className="input-base"
              />
            </div>
            <div>
              <label className="block text-slate-500 mb-1">Hãng / Giao thức</label>
              <select
                value={vpnForm.brand}
                onChange={(e) => setVpnForm({ ...vpnForm, brand: e.target.value })}
                className="input-base"
              >
                <option value="Dahua">Dahua / IMOU</option>
                <option value="IMOU">IMOU</option>
                <option value="Hikvision">Hikvision</option>
                <option value="EZVIZ">EZVIZ</option>
                <option value="ONVIF">ONVIF Chuẩn</option>
              </select>
            </div>
            <div>
              <label className="block text-slate-500 mb-1">Cổng RTSP</label>
              <input
                type="number"
                value={vpnForm.rtspPort}
                onChange={(e) =>
                  setVpnForm({ ...vpnForm, rtspPort: Number(e.target.value) || 554 })
                }
                className="input-base"
              />
            </div>
            <div>
              <label className="block text-slate-500 mb-1">Cổng ONVIF</label>
              <input
                type="number"
                value={vpnForm.onvifPort}
                onChange={(e) =>
                  setVpnForm({ ...vpnForm, onvifPort: Number(e.target.value) || 80 })
                }
                className="input-base"
              />
            </div>
            <div>
              <label className="block text-slate-500 mb-1">Tài khoản</label>
              <input
                value={vpnForm.username}
                onChange={(e) => setVpnForm({ ...vpnForm, username: e.target.value })}
                className="input-base"
              />
            </div>
            <div>
              <label className="block text-slate-500 mb-1">Mật khẩu / Verification Code</label>
              <input
                type="password"
                value={vpnForm.password}
                onChange={(e) => setVpnForm({ ...vpnForm, password: e.target.value })}
                placeholder="Nhập mật khẩu"
                className="input-base"
              />
            </div>
          </div>

          {routeMsg && (
            <div className="p-2.5 rounded-xl bg-slate-50 dark:bg-slate-800 border border-slate-200 dark:border-slate-700 font-medium">
              {routeMsg}
            </div>
          )}

          <div className="flex flex-wrap gap-2 pt-1">
            <button onClick={handleTestRoute} className="btn-secondary">
              Kiểm tra tuyến và cổng TCP
            </button>
            <button onClick={handleSaveVpnCam} className="btn-primary">
              Lưu vào danh mục camera
            </button>
          </div>
        </div>

        {/* Right: Local MCP Server */}
        <div className="lg:col-span-6 glass-card p-4 space-y-3">
          <div className="flex items-center justify-between">
            <h3 className="font-bold text-slate-800 dark:text-slate-100 flex items-center gap-1.5">
              <Server className="w-4 h-4 text-blue-600" />
              Endpoint JSON-RPC HTTP cho Agent bên ngoài
            </h3>
            <label className="flex items-center gap-2 font-bold text-blue-600 cursor-pointer">
              <input
                type="checkbox"
                checked={mcp.enabled}
                onChange={(e) => setMcp({ ...mcp, enabled: e.target.checked })}
                className="accent-blue-600"
              />
              Bật MCP Server
            </label>
          </div>

          <div className="grid grid-cols-2 gap-3">
            <div>
              <label className="block text-slate-500 mb-1">Host lắng nghe</label>
              <input
                value={mcp.host}
                onChange={(e) => setMcp({ ...mcp, host: e.target.value })}
                className="input-base font-mono"
              />
            </div>
            <div>
              <label className="block text-slate-500 mb-1">Cổng HTTP MCP</label>
              <input
                type="number"
                value={mcp.port}
                onChange={(e) => setMcp({ ...mcp, port: Number(e.target.value) || 3840 })}
                className="input-base font-mono"
              />
            </div>
            <div className="col-span-2">
              <label className="block text-slate-500 mb-1">Địa chỉ Endpoint</label>
              <input readOnly value={mcpEndpoint} className="input-base font-mono opacity-80" />
            </div>
            <div className="col-span-2">
              <label className="block text-slate-500 mb-1">Bearer Token xác thực</label>
              <div className="flex items-center gap-1.5">
                <input
                  type={showMcpToken ? "text" : "password"}
                  value={mcp.bearer_token}
                  onChange={(e) => setMcp({ ...mcp, bearer_token: e.target.value })}
                  placeholder="Nhấn Tạo token mới hoặc nhập thủ công"
                  className="input-base font-mono flex-1"
                />
                <button
                  type="button"
                  onClick={() => setShowMcpToken((v) => !v)}
                  title={showMcpToken ? "Ẩn token" : "Hiện token"}
                  className="btn-secondary px-2.5 py-2 shrink-0"
                >
                  {showMcpToken ? <EyeOff className="w-3.5 h-3.5" /> : <Eye className="w-3.5 h-3.5" />}
                </button>
                <button
                  type="button"
                  onClick={() => {
                    if (!mcp.bearer_token) return;
                    navigator.clipboard.writeText(mcp.bearer_token);
                    onNotify("Đã sao chép Bearer Token");
                  }}
                  title="Sao chép token"
                  className="btn-secondary px-2.5 py-2 shrink-0"
                >
                  <Copy className="w-3.5 h-3.5" />
                </button>
                <button
                  type="button"
                  onClick={handleGenerateMcpToken}
                  className="btn-primary py-2 px-3 shrink-0"
                >
                  <KeyRound className="w-3.5 h-3.5" />
                  Tạo token
                </button>
              </div>
            </div>
          </div>

          <div className="space-y-1">
            <div className="font-semibold text-slate-600 dark:text-slate-300">
              Phân quyền công cụ MCP
            </div>
            <div className="flex flex-wrap gap-3">
              <label className="flex items-center gap-1.5">
                <input
                  type="checkbox"
                  checked={mcp.allow_status}
                  onChange={(e) => setMcp({ ...mcp, allow_status: e.target.checked })}
                  className="accent-blue-600"
                />
                Trạng thái kênh (<code>camera_status</code>)
              </label>
              <label className="flex items-center gap-1.5">
                <input
                  type="checkbox"
                  checked={mcp.allow_snapshot}
                  onChange={(e) => setMcp({ ...mcp, allow_snapshot: e.target.checked })}
                  className="accent-blue-600"
                />
                Chụp ảnh (<code>camera_snapshot</code>)
              </label>
              <label className="flex items-center gap-1.5">
                <input
                  type="checkbox"
                  checked={mcp.allow_ptz}
                  onChange={(e) => setMcp({ ...mcp, allow_ptz: e.target.checked })}
                  className="accent-blue-600"
                />
                PTZ (<code>camera_ptz</code>)
              </label>
            </div>
          </div>

          <div>
            <label className="block text-slate-500 mb-1">Cấu hình JSON cho MCP Client</label>
            <textarea
              readOnly
              rows={6}
              value={mcpClientJson}
              className="input-base font-mono text-[11px]"
            />
          </div>

          <div className="flex justify-between">
            <button
              onClick={() => {
                navigator.clipboard.writeText(mcpClientJson);
                onNotify("Đã sao chép JSON cấu hình MCP Client");
              }}
              className="btn-secondary"
            >
              <Copy className="w-3.5 h-3.5" />
              Sao chép cấu hình MCP
            </button>
            <button onClick={handleSaveMcp} className="btn-primary">
              <Save className="w-3.5 h-3.5" />
              Lưu cấu hình MCP
            </button>
          </div>
        </div>
      </div>

      {/* 5. Guides & FAQ Footer */}
      <div ref={guideRef} className="glass-card p-4 space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <h3 className="font-bold text-slate-800 dark:text-slate-100">
            Hướng dẫn thiết lập Camera từ xa &amp; FAQ
          </h3>
          <div className="flex flex-wrap gap-1.5">
            {(
              [
                ["imou", "IMOU MCP & EZVIZ"],
                ["tailscale", "Tailscale Subnet Router (22 bước)"],
                ["wireguard", "WireGuard (10 bước)"],
                ["faq", "Câu hỏi thường gặp (FAQ)"],
              ] as const
            ).map(([k, lbl]) => (
              <button
                key={k}
                onClick={() => setGuideTab(k)}
                className={guideTab === k ? "btn-primary py-1" : "btn-secondary py-1"}
              >
                {lbl}
              </button>
            ))}
          </div>
        </div>

        <div className="p-3.5 rounded-xl bg-slate-50 dark:bg-slate-800/70 border border-slate-200/80 dark:border-slate-700 text-slate-600 dark:text-slate-300 leading-relaxed space-y-1.5">
          {guideTab === "imou" && (
            <>
              <div className="font-bold text-slate-800 dark:text-slate-100">
                Liên kết IMOU OpenAPI + Ghép luồng RTSP LAN/VPN
              </div>
              <ol className="list-decimal list-inside space-y-1">
                <li>Chọn vùng máy chủ IMOU phù hợp (Việt Nam / Châu Á chọn <code>openapi-sg.easy4ip.com</code>).</li>
                <li>Lấy <strong>AppId</strong> &amp; <strong>AppSecret</strong> tại <code>open.imoulife.com</code> và nhấn <strong>Kết nối OpenAPI</strong>.</li>
                <li>Nhấn <strong>Đồng bộ thiết bị</strong> để lấy danh sách Serial &amp; trạng thái Online/Offline từ IMOU Cloud.</li>
                <li>Với EZVIZ / IMOU qua VPN: dùng <strong>Safety Code / Verification Code</strong> làm mật khẩu RTSP (VD: <code>rtsp://admin:CODE@192.168.10.50:554/cam/realmonitor?channel=1&amp;subtype=0</code>).</li>
              </ol>
            </>
          )}
          {guideTab === "tailscale" && (
            <p>
              1. Cài Tailscale tại chi nhánh và chạy <code>tailscale up --advertise-routes=192.168.10.0/24</code>.<br />
              2. Vào Tailscale Admin Console → Machines → Edit route settings → bật phê duyệt Subnet Route.<br />
              3. Cài Tailscale trên máy trung tâm và nhấn <strong>Chẩn đoán lại VPN</strong> ở đầu trang để xác nhận tuyến.<br />
              4. Nhập IP nội bộ camera chi nhánh vào biểu mẫu bên trên → nhấn <strong>Kiểm tra tuyến và cổng TCP</strong> → <strong>Lưu vào danh mục camera</strong>.
            </p>
          )}
          {guideTab === "wireguard" && (
            <p>
              1. Tạo cặp khóa Private/Public Key trên router chi nhánh và máy Windows trung tâm.<br />
              2. Cấu hình <code>AllowedIPs = 192.168.10.0/24</code> trong tunnel WireGuard.<br />
              3. Kích hoạt tunnel trên ứng dụng WireGuard Windows → nhấn <strong>Chẩn đoán lại VPN</strong> để thấy badge <em>Đang hoạt động</em>.<br />
              4. Thêm camera bằng IP LAN từ xa và luôn giữ tùy chọn RTSP over TCP.
            </p>
          )}
          {guideTab === "faq" && (
            <p>
              • <strong>Vì sao Tailscale báo &ldquo;Chưa cài&rdquo;?</strong> Máy Windows chưa cài Tailscale CLI hoặc chưa thêm vào PATH.<br />
              • <strong>IMOU OpenAPI khác gì RTSP LAN?</strong> OpenAPI giúp đồng bộ danh sách thiết bị từ Cloud; luồng video mượt độ trễ thấp nhất vẫn nên đi qua RTSP LAN hoặc Tailscale/WireGuard VPN.
            </p>
          )}
        </div>
      </div>
    </div>
  );
};
