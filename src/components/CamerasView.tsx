import React, { useEffect, useMemo, useState } from "react";
import {
  Activity,
  ChevronDown,
  ChevronUp,
  Download,
  Globe,
  Layers,
  Pencil,
  Plus,
  Radar,
  RefreshCw,
  Server,
  Sparkles,
  Trash2,
  Upload,
  Wifi,
  X,
} from "lucide-react";
import { api } from "../api";
import type {
  AutoProbeResult,
  Camera,
  DiscoveredDevice,
  NetworkInterfaceInfo,
  NvrDevice,
  ProbeResult,
  RemoteSite,
} from "../types";

interface CamerasViewProps {
  cameras: Camera[];
  nvrs: NvrDevice[];
  discovered: DiscoveredDevice[];
  scanning: boolean;
  onScanLan: (bindIp?: string) => void;
  onRefresh: () => void;
  onNotify: (msg: string) => void;
}

interface RtspPreset {
  id: string;
  label: string;
  brand: string;
  mainPath: string;
  subPath: string;
  rtspPort: number;
  onvifPort: number;
  controlProtocol: string;
  scheme?: "rtsp" | "dvrip";
}

const RTSP_PRESETS: RtspPreset[] = [
  {
    id: "imou",
    label: "IMOU (Tự động RTSP 554 + Dahua/ONVIF · /cam/realmonitor?channel=1&subtype=0 & 1)",
    brand: "IMOU",
    mainPath: "/cam/realmonitor?channel=1&subtype=0",
    subPath: "/cam/realmonitor?channel=1&subtype=1",
    rtspPort: 554,
    onvifPort: 80,
    controlProtocol: "auto",
  },
  {
    id: "dahua",
    label: "Dahua / KBVision (Dahua HTTP CGI · không cần ONVIF)",
    brand: "Dahua",
    mainPath: "/cam/realmonitor?channel=1&subtype=0",
    subPath: "/cam/realmonitor?channel=1&subtype=1",
    rtspPort: 554,
    onvifPort: 80,
    controlProtocol: "dahua_cgi",
  },
  {
    id: "hikvision",
    label: "Hikvision / HiLook (ISAPI HTTP/XML · không cần ONVIF)",
    brand: "Hikvision",
    mainPath: "/Streaming/Channels/101",
    subPath: "/Streaming/Channels/102",
    rtspPort: 554,
    onvifPort: 80,
    controlProtocol: "hikvision_isapi",
  },
  {
    id: "ezviz",
    label: "EZVIZ (ISAPI / RTSP 554 · /h264/ch1/main/av_stream & sub)",
    brand: "EZVIZ",
    mainPath: "/h264/ch1/main/av_stream",
    subPath: "/h264/ch1/sub/av_stream",
    rtspPort: 554,
    onvifPort: 80,
    controlProtocol: "hikvision_isapi",
  },
  {
    id: "danale",
    label: "Danale / Zesic / J-Tech / ZOSI (Hi3510 CGI / RTSP 554 · /11 & /12)",
    brand: "Danale",
    mainPath: "/11",
    subPath: "/12",
    rtspPort: 554,
    onvifPort: 80,
    controlProtocol: "hi3510_cgi",
  },
  {
    id: "danale_live",
    label: "Danale / Zesic (biến thể /live/ch00_0 & /live/ch00_1)",
    brand: "Zesic",
    mainPath: "/live/ch00_0",
    subPath: "/live/ch00_1",
    rtspPort: 554,
    onvifPort: 80,
    controlProtocol: "hi3510_cgi",
  },
  {
    id: "dvrip",
    label: "XMEye / iCSee / J-Tech / OEM DVRIP (TCP 34567 · dvrip:// qua go2rtc)",
    brand: "XMEye",
    mainPath: "dvrip://?channel=0&subtype=0",
    subPath: "dvrip://?channel=0&subtype=1",
    rtspPort: 34567,
    onvifPort: 80,
    controlProtocol: "dvrip",
    scheme: "dvrip",
  },
  {
    id: "tapo",
    label: "TP-Link Tapo (LAN Camera Account · RTSP 554 /stream1 & /stream2)",
    brand: "Tapo",
    mainPath: "/stream1",
    subPath: "/stream2",
    rtspPort: 554,
    onvifPort: 2020,
    controlProtocol: "auto",
  },
  {
    id: "uniview",
    label: "Uniview (RTSP 554 · /unicast/c1/s0/live & s1)",
    brand: "Uniview",
    mainPath: "/unicast/c1/s0/live",
    subPath: "/unicast/c1/s1/live",
    rtspPort: 554,
    onvifPort: 80,
    controlProtocol: "onvif",
  },
  {
    id: "onvif",
    label: "ONVIF / RTSP Chuẩn (/stream1 & /stream2)",
    brand: "ONVIF",
    mainPath: "/stream1",
    subPath: "/stream2",
    rtspPort: 554,
    onvifPort: 80,
    controlProtocol: "onvif",
  },
];

const BRANDS = [
  "IMOU",
  "Dahua",
  "KBVision",
  "Hikvision",
  "HiLook",
  "EZVIZ",
  "Danale",
  "Zesic",
  "J-Tech",
  "ZOSI",
  "XMEye",
  "Tapo",
  "Uniview",
  "ONVIF",
];

function extractPathFromRtsp(url: string, fallback: string): string {
  if (!url.trim()) return fallback;
  if (url.startsWith("dvrip://")) return url;
  const idx = url.indexOf("://");
  if (idx === -1) return url.startsWith("/") ? url : `/${url}`;
  const slash = url.indexOf("/", idx + 3);
  return slash >= 0 ? url.slice(slash) : fallback;
}

function buildFullRtsp(
  ip: string,
  port: number,
  user: string,
  pass: string,
  pathOrUrl: string
): string {
  const trimmed = pathOrUrl.trim();
  const encPass = pass.replace(/@/g, "%40");
  const auth = user.trim() ? `${user.trim()}:${encPass}@` : "";
  if (trimmed.startsWith("dvrip://")) {
    if (trimmed.startsWith("dvrip://?")) {
      const q = trimmed.slice("dvrip://".length);
      return `dvrip://${auth}${ip.trim()}:${port || 34567}${q}`;
    }
    return trimmed;
  }
  if (trimmed.startsWith("rtsp://") || trimmed.startsWith("http://")) return trimmed;
  const cleanPath = trimmed.startsWith("/") ? trimmed : `/${trimmed}`;
  return `rtsp://${auth}${ip.trim()}:${port}${cleanPath}`;
}

/** Adapts a channel-1 RTSP or DVRIP path template to lens/channel N (for 2–4 lens multi-sensor cameras). */
function adaptPathForChannel(pathTemplate: string, channel: number, isSub: boolean): string {
  const ch = Math.max(1, channel);
  if (ch === 1) return pathTemplate;
  const ch0 = ch - 1;
  if (pathTemplate.includes("channel=1")) {
    return pathTemplate.replace(/channel=1/g, `channel=${ch}`);
  }
  if (pathTemplate.includes("/Streaming/Channels/101")) {
    return pathTemplate.replace("/Streaming/Channels/101", `/Streaming/Channels/${ch}01`);
  }
  if (pathTemplate.includes("/Streaming/Channels/102")) {
    return pathTemplate.replace("/Streaming/Channels/102", `/Streaming/Channels/${ch}02`);
  }
  if (pathTemplate.includes("/h264/ch1/")) {
    return pathTemplate.replace("/h264/ch1/", `/h264/ch${ch}/`);
  }
  if (pathTemplate.includes("/unicast/c1/")) {
    return pathTemplate.replace("/unicast/c1/", `/unicast/c${ch}/`);
  }
  if (pathTemplate === "/11") return `/${ch}1`;
  if (pathTemplate === "/12") return `/${ch}2`;
  if (pathTemplate === "/ucast/11") return `/ucast/${ch}1`;
  if (pathTemplate === "/ucast/12") return `/ucast/${ch}2`;
  if (pathTemplate.includes("/live/ch00_")) {
    return pathTemplate.replace("/live/ch00_", `/live/ch${String(ch0).padStart(2, "0")}_`);
  }
  if (pathTemplate.includes("/ch0_")) {
    return pathTemplate.replace("/ch0_", `/ch${ch0}_`);
  }
  if (pathTemplate.startsWith("dvrip://") && pathTemplate.includes("channel=0")) {
    return pathTemplate.replace("channel=0", `channel=${ch0}`);
  }
  if (pathTemplate === "/stream1" || pathTemplate === "/stream2") {
    return `/stream${(ch - 1) * 2 + (isSub ? 2 : 1)}`;
  }
  return pathTemplate;
}

export const CamerasView: React.FC<CamerasViewProps> = ({
  cameras,
  nvrs,
  discovered,
  scanning,
  onScanLan,
  onRefresh,
  onNotify,
}) => {
  const [search, setSearch] = useState("");
  const [selectedIds, setSelectedIds] = useState<string[]>([]);
  const [bulkAction, setBulkAction] = useState("sub");
  const [checkingHealth, setCheckingHealth] = useState(false);
  const [healthCollapsed, setHealthCollapsed] = useState(false);
  const [healthFilterCam, setHealthFilterCam] = useState("all");
  const [probeMap, setProbeMap] = useState<Record<string, ProbeResult>>({});
  const [probingAll, setProbingAll] = useState(false);

  // NIC selector & remote sites
  const [nics, setNics] = useState<NetworkInterfaceInfo[]>([]);
  const [selectedNicIp, setSelectedNicIp] = useState("all");
  const [sites, setSites] = useState<RemoteSite[]>([]);

  // Batch Add Modal
  const [showBatchAdd, setShowBatchAdd] = useState(false);
  const [batchUser, setBatchUser] = useState("admin");
  const [batchPass, setBatchPass] = useState("");
  const [batchSelectedIps, setBatchSelectedIps] = useState<string[]>([]);

  // Add / Edit Camera Modal
  const [showAddCam, setShowAddCam] = useState(false);
  const [editingOriginalPass, setEditingOriginalPass] = useState("");
  const [selectedPresetId, setSelectedPresetId] = useState("imou");
  const [camForm, setCamForm] = useState({
    id: "",
    name: "",
    brand: "IMOU",
    model: "IP Camera",
    ip: "",
    port: 554,
    onvif_port: 80,
    username: "admin",
    password: "",
    main_path: "/cam/realmonitor?channel=1&subtype=0",
    sub_path: "/cam/realmonitor?channel=1&subtype=1",
    stream_profile: "sub",
    use_tcp: true,
    group_name: "Mặc định (LAN tại chỗ)",
    channel: 1,
    role: "normal",
    ptz_supported: true,
    onvif_pullpoint: false,
    control_protocol: "auto",
    serial: "",
    mac: "",
  });
  const [probeRes, setProbeRes] = useState<ProbeResult | null>(null);
  const [autoProbeRes, setAutoProbeRes] = useState<AutoProbeResult | null>(null);
  const [lensCount, setLensCount] = useState<number>(1);
  const [autoProbing, setAutoProbing] = useState(false);
  const [probing, setProbing] = useState(false);

  // Add NVR / DDNS Modal
  const [showAddNvr, setShowAddNvr] = useState(false);
  const [nvrModalMode, setNvrModalMode] = useState<"lan" | "ddns">("lan");
  const [nvrForm, setNvrForm] = useState({
    name: "Đầu ghi NVR 16CH",
    brand: "Hikvision",
    host: "",
    http_port: 80,
    rtsp_port: 554,
    server_port: 8000,
    username: "admin",
    password: "",
    channel_count: 8,
    use_tcp: true,
  });

  useEffect(() => {
    api
      .listNetworkInterfaces()
      .then((list) => {
        setNics(list);
      })
      .catch(() => {});
    api
      .getCloudAccounts()
      .then((st) => setSites(st.sites || []))
      .catch(() => {});
  }, []);

  const onlineCount = cameras.filter((c) => c.status === "online").length;
  const offlineCount = cameras.length - onlineCount;

  const filteredCams = useMemo(() => {
    const q = search.trim().toLowerCase();
    if (!q) return cameras;
    return cameras.filter(
      (c) =>
        c.name.toLowerCase().includes(q) ||
        c.ip.toLowerCase().includes(q) ||
        c.brand.toLowerCase().includes(q) ||
        c.model.toLowerCase().includes(q)
    );
  }, [cameras, search]);

  const applyPreset = (presetId: string) => {
    setSelectedPresetId(presetId);
    const p = RTSP_PRESETS.find((x) => x.id === presetId);
    if (!p) return;
    setCamForm((prev) => ({
      ...prev,
      brand: p.brand,
      main_path: p.mainPath,
      sub_path: p.subPath,
      port: p.rtspPort,
      onvif_port: p.onvifPort,
      control_protocol: p.controlProtocol,
    }));
  };

  const openBlankAdd = () => {
    setProbeRes(null);
    setLensCount(1);
    setEditingOriginalPass("");
    setSelectedPresetId("imou");
    setCamForm({
      id: "",
      name: "",
      brand: "IMOU",
      model: "IP Camera",
      ip: "",
      port: 554,
      onvif_port: 80,
      username: "admin",
      password: "",
      main_path: "/cam/realmonitor?channel=1&subtype=0",
      sub_path: "/cam/realmonitor?channel=1&subtype=1",
      stream_profile: "sub",
      use_tcp: true,
      group_name: "Mặc định (LAN tại chỗ)",
      channel: 1,
      role: "normal",
      ptz_supported: true,
      onvif_pullpoint: false,
      control_protocol: "auto",
      serial: "",
      mac: "",
    });
    setAutoProbeRes(null);
    setShowAddCam(true);
  };

  const openQuickAdd = (dev: DiscoveredDevice) => {
    setProbeRes(null);
    setLensCount(1);
    setEditingOriginalPass("");
    const preset =
      RTSP_PRESETS.find((p) => p.brand.toLowerCase() === dev.brand.toLowerCase()) ||
      RTSP_PRESETS[0];
    setSelectedPresetId(preset.id);
    setCamForm({
      id: "",
      name: `${dev.brand} ${dev.ip}`,
      brand: dev.brand,
      model: dev.model,
      ip: dev.ip,
      port: dev.rtsp_port || 554,
      onvif_port: dev.onvif_port || 80,
      username: "admin",
      password: "",
      main_path: preset.mainPath,
      sub_path: preset.subPath,
      stream_profile: "sub",
      use_tcp: true,
      group_name: "Mặc định (LAN tại chỗ)",
      channel: 1,
      role: "normal",
      ptz_supported: true,
      onvif_pullpoint: false,
      control_protocol: preset.controlProtocol,
      serial: dev.serial,
      mac: dev.mac,
    });
    setAutoProbeRes(null);
    setShowAddCam(true);
  };

  const openEditCam = (cam: Camera) => {
    setProbeRes(null);
    setLensCount(1);
    setEditingOriginalPass(cam.password);
    const preset =
      RTSP_PRESETS.find((p) => p.brand.toLowerCase() === cam.brand.toLowerCase()) ||
      RTSP_PRESETS[5];
    setSelectedPresetId(preset.id);
    setCamForm({
      id: cam.id,
      name: cam.name,
      brand: cam.brand,
      model: cam.model,
      ip: cam.ip,
      port: cam.port,
      onvif_port: cam.onvif_port,
      username: cam.username,
      password: "",
      main_path: extractPathFromRtsp(cam.main_rtsp, preset.mainPath),
      sub_path: extractPathFromRtsp(cam.sub_rtsp, preset.subPath),
      stream_profile: cam.stream_profile || "sub",
      use_tcp: cam.use_tcp,
      group_name: cam.group_name || "Mặc định (LAN tại chỗ)",
      channel: cam.channel || 1,
      role: cam.role || "normal",
      ptz_supported: cam.ptz_supported ?? true,
      onvif_pullpoint: cam.onvif_pullpoint ?? false,
      control_protocol: cam.control_protocol || "auto",
      serial: cam.serial,
      mac: cam.mac,
    });
    setAutoProbeRes(null);
    setShowAddCam(true);
  };

  const effectivePassword = camForm.password || editingOriginalPass;

  const handleAutoProbe = async () => {
    if (!camForm.ip.trim()) {
      onNotify("Nhập Địa chỉ IP trước khi tự dò giao thức");
      return;
    }
    setAutoProbing(true);
    setAutoProbeRes(null);
    try {
      const r = await api.autoProbeCameraProtocol(
        camForm.ip.trim(),
        camForm.port,
        camForm.onvif_port,
        camForm.username,
        effectivePassword,
        camForm.brand
      );
      setAutoProbeRes(r);
      if (r.ok || r.main_path || r.detected_brand) {
        setCamForm((prev) => ({
          ...prev,
          brand: r.detected_brand || prev.brand,
          model: r.detected_model || prev.model,
          port: r.rtsp_port || prev.port,
          onvif_port: r.http_port || prev.onvif_port,
          main_path: r.main_path || prev.main_path,
          sub_path: r.sub_path || prev.sub_path,
          control_protocol: r.detected_protocol || prev.control_protocol,
        }));
      }
      if (r.ok) {
        if (r.detected_lenses && r.detected_lenses.length > 1 && !camForm.id) {
          setLensCount(r.detected_lenses.length);
          onNotify(
            `Đã phát hiện camera đa ống kính: ${r.detected_lenses.length} mắt (${r.detected_brand})`
          );
        } else {
          onNotify(`Đã tự dò giao thức gốc: ${r.detected_protocol} (${r.detected_brand})`);
        }
      }
    } catch (e) {
      onNotify(`Lỗi dò giao thức: ${String(e)}`);
    } finally {
      setAutoProbing(false);
    }
  };

  const handleProbe = async () => {
    if (!camForm.ip.trim()) {
      onNotify("Nhập Địa chỉ IP trước khi thử kết nối");
      return;
    }
    const url = buildFullRtsp(
      camForm.ip,
      camForm.port,
      camForm.username,
      effectivePassword,
      camForm.main_path
    );
    setProbing(true);
    setProbeRes(null);
    try {
      const r = await api.probeRtspStream(url, camForm.use_tcp);
      setProbeRes(r);
    } catch (e) {
      setProbeRes({
        ok: false,
        codec: "",
        width: 0,
        height: 0,
        fps: "",
        bitrate_kbps: 0,
        message: String(e),
      });
    } finally {
      setProbing(false);
    }
  };

  const handleSaveCam = async () => {
    if (!camForm.name.trim() || !camForm.ip.trim()) {
      onNotify("Vui lòng nhập Tên camera và Địa chỉ IP");
      return;
    }
    const pass = effectivePassword;
    const existing = cameras.find((c) => c.id === camForm.id);
    const totalLenses = !camForm.id ? Math.max(1, Math.min(4, lensCount)) : 1;

    try {
      if (totalLenses > 1) {
        for (let idx = 1; idx <= totalLenses; idx++) {
          const probedLens = autoProbeRes?.detected_lenses?.find((l) => l.channel === idx);
          const mPath =
            probedLens?.main_path || adaptPathForChannel(camForm.main_path, idx, false);
          const sPath =
            probedLens?.sub_path || adaptPathForChannel(camForm.sub_path, idx, true);
          const main_rtsp = buildFullRtsp(camForm.ip, camForm.port, camForm.username, pass, mPath);
          const sub_rtsp = buildFullRtsp(camForm.ip, camForm.port, camForm.username, pass, sPath);
          await api.saveCamera({
            id: "",
            name: `${camForm.name.trim()} · Mắt ${idx}`,
            brand: camForm.brand,
            model: `${camForm.model} (Mắt ${idx}/${totalLenses})`,
            ip: camForm.ip.trim(),
            port: camForm.port,
            onvif_port: camForm.onvif_port,
            username: camForm.username,
            password: pass,
            main_rtsp,
            sub_rtsp,
            use_tcp: camForm.use_tcp,
            stream_profile: camForm.stream_profile,
            group_name: camForm.group_name,
            nvr_id: null,
            channel: idx,
            recording_mode: "off",
            ai_enabled: false,
            status: "unknown",
            serial: camForm.serial,
            mac: camForm.mac,
            role: camForm.role,
            ptz_supported: camForm.ptz_supported,
            onvif_pullpoint: camForm.onvif_pullpoint,
            control_protocol: camForm.control_protocol || "auto",
            created_at: "",
          });
        }
        setShowAddCam(false);
        onRefresh();
        onNotify(`Đã lưu ${totalLenses} mắt của camera ${camForm.name} (cùng IP ${camForm.ip}) và đồng bộ go2rtc`);
        return;
      }

      const main_rtsp = buildFullRtsp(
        camForm.ip,
        camForm.port,
        camForm.username,
        pass,
        camForm.main_path
      );
      const sub_rtsp = buildFullRtsp(
        camForm.ip,
        camForm.port,
        camForm.username,
        pass,
        camForm.sub_path
      );
      await api.saveCamera({
        id: camForm.id,
        name: camForm.name.trim(),
        brand: camForm.brand,
        model: camForm.model,
        ip: camForm.ip.trim(),
        port: camForm.port,
        onvif_port: camForm.onvif_port,
        username: camForm.username,
        password: pass,
        main_rtsp,
        sub_rtsp,
        use_tcp: camForm.use_tcp,
        stream_profile: camForm.stream_profile,
        group_name: camForm.group_name,
        nvr_id: existing?.nvr_id ?? null,
        channel: camForm.channel,
        recording_mode: existing?.recording_mode ?? "off",
        ai_enabled: existing?.ai_enabled ?? false,
        status: existing?.status ?? "unknown",
        serial: camForm.serial,
        mac: camForm.mac,
        role: camForm.role,
        ptz_supported: camForm.ptz_supported,
        onvif_pullpoint: camForm.onvif_pullpoint,
        control_protocol: camForm.control_protocol || "auto",
        created_at: existing?.created_at ?? "",
      });
      setShowAddCam(false);
      onRefresh();
      onNotify(`Đã lưu camera ${camForm.name} và đồng bộ vào go2rtc`);
    } catch (e) {
      onNotify(`Lỗi lưu camera: ${e}`);
    }
  };

  const handleOpenBatchAdd = () => {
    const unsaved = discovered.filter((d) => !d.already_saved).map((d) => d.ip);
    setBatchSelectedIps(unsaved);
    setShowBatchAdd(true);
  };

  const handleConfirmBatchAdd = async () => {
    const targets = discovered.filter((d) => batchSelectedIps.includes(d.ip));
    if (targets.length === 0) {
      onNotify("Hãy chọn ít nhất 1 thiết bị để thêm hàng loạt");
      return;
    }
    let added = 0;
    for (const dev of targets) {
      const preset =
        RTSP_PRESETS.find((p) => p.brand.toLowerCase() === dev.brand.toLowerCase()) ||
        RTSP_PRESETS[0];
      const main_rtsp = buildFullRtsp(
        dev.ip,
        dev.rtsp_port || 554,
        batchUser,
        batchPass,
        preset.mainPath
      );
      const sub_rtsp = buildFullRtsp(
        dev.ip,
        dev.rtsp_port || 554,
        batchUser,
        batchPass,
        preset.subPath
      );
      await api
        .saveCamera({
          id: "",
          name: `${dev.brand} ${dev.ip.split(".").pop()}`,
          brand: dev.brand,
          model: dev.model,
          ip: dev.ip,
          port: dev.rtsp_port || 554,
          onvif_port: dev.onvif_port || 80,
          username: batchUser,
          password: batchPass,
          main_rtsp,
          sub_rtsp,
          use_tcp: true,
          stream_profile: "sub",
          group_name: "Mặc định (LAN tại chỗ)",
          nvr_id: null,
          channel: 1,
          recording_mode: "off",
          ai_enabled: false,
          status: "unknown",
          serial: dev.serial,
          mac: dev.mac,
          role: "normal",
          ptz_supported: true,
          onvif_pullpoint: false,
          created_at: "",
        })
        .catch(() => {});
      added++;
    }
    setShowBatchAdd(false);
    onRefresh();
    onNotify(`Đã thêm hàng loạt ${added} camera và đồng bộ vào go2rtc!`);
  };

  const handleProbeAllResolutions = async () => {
    if (cameras.length === 0) {
      onNotify("Chưa có camera nào để kiểm tra độ phân giải");
      return;
    }
    setProbingAll(true);
    setHealthCollapsed(false);
    onNotify(`Đang đo độ phân giải / codec ffprobe cho ${cameras.length} camera...`);
    const next: Record<string, ProbeResult> = { ...probeMap };
    for (const c of cameras) {
      const r = await api
        .probeRtspStream(c.main_rtsp || c.sub_rtsp, c.use_tcp)
        .catch(() => null);
      if (r) next[c.id] = r;
    }
    setProbeMap(next);
    setProbingAll(false);
    onNotify("Đã hoàn tất kiểm tra độ phân giải camera bằng ffprobe");
  };

  const handleSaveNvr = async () => {
    if (!nvrForm.name.trim() || !nvrForm.host.trim()) {
      onNotify("Vui lòng nhập tên và địa chỉ IP/DDNS đầu ghi NVR");
      return;
    }
    try {
      await api.saveNvrWithChannels({
        id: "",
        ...nvrForm,
        status: "unknown",
        created_at: "",
      });
      setShowAddNvr(false);
      onRefresh();
      onNotify(`Đã thêm đầu ghi ${nvrForm.name} (${nvrForm.channel_count} kênh)`);
    } catch (e) {
      onNotify(`Lỗi thêm NVR: ${e}`);
    }
  };

  const handleCheckHealth = async () => {
    setCheckingHealth(true);
    try {
      await api.checkCamerasHealth();
      onRefresh();
      onNotify("Đã cập nhật trạng thái kết nối toàn bộ camera");
    } catch (e) {
      onNotify(String(e));
    } finally {
      setCheckingHealth(false);
    }
  };

  const handleBulkApply = async () => {
    if (selectedIds.length === 0) return;
    for (const id of selectedIds) {
      const cam = cameras.find((c) => c.id === id);
      if (!cam) continue;
      if (bulkAction === "delete") {
        await api.deleteCamera(id);
      } else if (bulkAction === "main" || bulkAction === "sub") {
        await api.saveCamera({ ...cam, stream_profile: bulkAction });
      } else if (bulkAction === "rec_on") {
        await api.setCameraRecording(id, "24x7").catch(() => {});
      } else if (bulkAction === "rec_off") {
        await api.setCameraRecording(id, "off").catch(() => {});
      }
    }
    setSelectedIds([]);
    onRefresh();
    onNotify("Đã áp dụng thao tác hàng loạt");
  };

  const handleExportCsv = () => {
    const header = "name,brand,model,ip,port,onvif_port,username,password,main_rtsp,sub_rtsp,role\n";
    const rows = cameras
      .map((c) =>
        [
          c.name,
          c.brand,
          c.model,
          c.ip,
          c.port,
          c.onvif_port,
          c.username,
          c.password,
          c.main_rtsp,
          c.sub_rtsp,
          c.role,
        ]
          .map((v) => `"${String(v).replace(/"/g, '""')}"`)
          .join(",")
      )
      .join("\n");
    const blob = new Blob([header + rows], { type: "text/csv;charset=utf-8;" });
    const a = document.createElement("a");
    a.href = URL.createObjectURL(blob);
    a.download = `cameras_export_${Date.now()}.csv`;
    a.click();
    onNotify("Đã xuất danh sách camera ra tệp CSV");
  };

  const handleImportCsv = (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (!file) return;
    const reader = new FileReader();
    reader.onload = async () => {
      const lines = String(reader.result || "")
        .split(/\r?\n/)
        .slice(1)
        .filter((l) => l.trim());
      let count = 0;
      for (const line of lines) {
        const cols = line.split(",").map((s) => s.replace(/^"|"$/g, ""));
        if (cols.length >= 4 && cols[3]) {
          await api
            .saveCamera({
              id: "",
              name: cols[0] || `Cam ${cols[3]}`,
              brand: cols[1] || "ONVIF",
              model: cols[2] || "IP Camera",
              ip: cols[3],
              port: Number(cols[4]) || 554,
              onvif_port: Number(cols[5]) || 80,
              username: cols[6] || "admin",
              password: cols[7] || "",
              main_rtsp: cols[8] || "",
              sub_rtsp: cols[9] || "",
              use_tcp: true,
              stream_profile: "sub",
              group_name: "CSV Import",
              nvr_id: null,
              channel: 1,
              recording_mode: "off",
              ai_enabled: false,
              status: "unknown",
              serial: "",
              mac: "",
              role: cols[10] || "normal",
              ptz_supported: true,
              onvif_pullpoint: false,
              created_at: "",
            })
            .catch(() => {});
          count++;
        }
      }
      onRefresh();
      onNotify(`Đã nhập ${count} camera từ tệp CSV`);
    };
    reader.readAsText(file);
  };

  const healthCameras = cameras.filter(
    (c) => healthFilterCam === "all" || c.id === healthFilterCam
  );

  return (
    <div className="h-full flex flex-col gap-3 p-4 overflow-y-auto">
      {/* Top Management Header */}
      <div className="glass-card p-4 space-y-3">
        <div>
          <h2 className="text-sm font-bold text-slate-800 dark:text-slate-100">
            Quản lý Thiết bị &amp; Danh mục Camera
          </h2>
          <p className="text-xs text-slate-500 dark:text-slate-400">
            Quét thiết bị ONVIF / SADP / DHIP theo card mạng, quản lý camera IP &amp; đầu ghi NVR/DVR/DDNS, kiểm tra độ phân giải qua ffprobe.
          </p>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <span className="px-3 py-1.5 rounded-full bg-emerald-50 dark:bg-emerald-950/60 text-emerald-700 dark:text-emerald-300 text-xs font-bold">
            {cameras.length} kênh
          </span>
          <button onClick={openBlankAdd} className="btn-primary">
            <Plus className="w-3.5 h-3.5" />
            Thêm camera
          </button>
          <button
            onClick={() => {
              setNvrModalMode("lan");
              setNvrForm((f) => ({ ...f, name: "Đầu ghi NVR LAN" }));
              setShowAddNvr(true);
            }}
            className="btn-secondary"
          >
            <Server className="w-3.5 h-3.5" />
            Thêm đầu ghi NVR
          </button>
          <button
            onClick={() => {
              setNvrModalMode("ddns");
              setNvrForm((f) => ({ ...f, name: "Đầu ghi DDNS Từ xa" }));
              setShowAddNvr(true);
            }}
            className="btn-secondary border-blue-200 dark:border-blue-800 text-blue-700 dark:text-blue-300"
          >
            <Globe className="w-3.5 h-3.5" />
            Thêm đầu ghi qua Tên miền
          </button>
          <button onClick={handleCheckHealth} disabled={checkingHealth} className="btn-secondary">
            <RefreshCw className={`w-3.5 h-3.5 ${checkingHealth ? "animate-spin" : ""}`} />
            Làm mới DDNS
          </button>
          <button
            onClick={handleProbeAllResolutions}
            disabled={probingAll}
            className="btn-secondary"
          >
            <Activity className={`w-3.5 h-3.5 ${probingAll ? "animate-spin" : ""}`} />
            {probingAll ? "Đang đo ffprobe..." : "Kiểm tra độ phân giải camera"}
          </button>
        </div>
      </div>

      {/* ONVIF / SADP / DHIP Discovery Card with NIC Selector + Batch Add */}
      <div className="glass-card p-4 space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div>
            <h3 className="text-xs font-bold text-slate-800 dark:text-slate-100">
              Tìm thiết bị LAN (ONVIF / SADP / DHIP · IMOU / EZVIZ / Hikvision / Dahua)
            </h3>
            <p className="text-[11px] text-slate-500 dark:text-slate-400">
              Tìm thấy <strong>{discovered.length}</strong> thiết bị trên mạng LAN.
            </p>
          </div>
          <div className="flex flex-wrap items-center gap-2">
            <select
              value={selectedNicIp}
              onChange={(e) => setSelectedNicIp(e.target.value)}
              className="input-base w-52 py-1.5"
              title="Chọn card mạng LAN để quét"
            >
              <option value="all">Tất cả card mạng (0.0.0.0)</option>
              {nics.map((n) => (
                <option key={n.ip} value={n.ip}>
                  {n.name} · {n.cidr}
                </option>
              ))}
            </select>
            <button
              onClick={() => onScanLan(selectedNicIp)}
              disabled={scanning}
              className="btn-primary"
            >
              <Radar className={`w-3.5 h-3.5 ${scanning ? "animate-spin" : ""}`} />
              {scanning ? "Đang quét..." : "Tìm thiết bị"}
            </button>
            <button
              onClick={handleOpenBatchAdd}
              disabled={discovered.length === 0}
              className="btn-secondary"
            >
              <Layers className="w-3.5 h-3.5" />
              Thêm hàng loạt
            </button>
          </div>
        </div>

        <div className="overflow-x-auto rounded-xl border border-slate-200/80 dark:border-slate-700 max-h-64 overflow-y-auto">
          <table className="w-full text-left text-xs">
            <thead className="bg-slate-50/90 dark:bg-slate-800/80 text-slate-500 dark:text-slate-400 sticky top-0">
              <tr>
                <th className="py-2.5 px-3 font-semibold">IP &amp; Cổng</th>
                <th className="py-2.5 px-3 font-semibold">Hãng / Model</th>
                <th className="py-2.5 px-3 font-semibold">Serial / MAC</th>
                <th className="py-2.5 px-3 font-semibold">Trạng thái</th>
                <th className="py-2.5 px-3 font-semibold text-right">Thao tác</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-slate-200/70 dark:divide-slate-800">
              {discovered.length === 0 ? (
                <tr>
                  <td colSpan={5} className="py-6 text-center text-slate-400">
                    Nhấn <strong>Tìm thiết bị</strong> để tự động dò tìm camera ONVIF, Dahua/IMOU DHIP và Hikvision SADP.
                  </td>
                </tr>
              ) : (
                discovered.map((d) => (
                  <tr key={d.ip} className="hover:bg-blue-50/40 dark:hover:bg-slate-800/40">
                    <td className="py-2.5 px-3">
                      <div className="font-bold text-slate-800 dark:text-slate-100">{d.ip}</div>
                      <div className="text-[10px] text-slate-400">
                        ONVIF {d.onvif_port} · RTSP {d.rtsp_port}
                      </div>
                    </td>
                    <td className="py-2.5 px-3">
                      <span className="font-semibold text-slate-700 dark:text-slate-200">
                        {d.brand}
                      </span>{" "}
                      · <span className="text-slate-500">{d.model}</span>
                    </td>
                    <td className="py-2.5 px-3 font-mono text-[11px] text-slate-500">
                      {d.serial} {d.mac ? `/ ${d.mac}` : ""}
                    </td>
                    <td className="py-2.5 px-3">
                      <span
                        className={`px-2 py-0.5 rounded-full text-[10px] font-semibold ${
                          d.already_saved
                            ? "bg-emerald-50 text-emerald-700 border border-emerald-200"
                            : "bg-slate-100 dark:bg-slate-800 text-slate-600 dark:text-slate-300"
                        }`}
                      >
                        {d.already_saved ? "Đã lưu" : "Chưa lưu"}
                      </span>
                    </td>
                    <td className="py-2.5 px-3 text-right">
                      <button onClick={() => openQuickAdd(d)} className="btn-secondary py-1">
                        + Thêm nhanh
                      </button>
                    </td>
                  </tr>
                ))
              )}
            </tbody>
          </table>
        </div>
      </div>

      {/* Health & Resolution Card */}
      <div className="glass-card p-4 space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2.5">
            <Activity className="w-4 h-4 text-blue-600" />
            <span className="text-xs font-bold text-slate-800 dark:text-slate-100">
              Sức khỏe &amp; Trạng thái Kết nối Camera
            </span>
            <span className="px-2.5 py-0.5 rounded-full bg-emerald-50 dark:bg-emerald-950/60 text-emerald-700 dark:text-emerald-300 text-[11px] font-bold">
              {onlineCount} Online
            </span>
            <span className="px-2.5 py-0.5 rounded-full bg-slate-100 dark:bg-slate-800 text-slate-600 dark:text-slate-300 text-[11px] font-bold">
              {offlineCount} Offline
            </span>
          </div>

          <div className="flex items-center gap-2">
            <select
              value={healthFilterCam}
              onChange={(e) => setHealthFilterCam(e.target.value)}
              className="input-base w-44 py-1"
            >
              <option value="all">Tất cả camera</option>
              {cameras.map((c) => (
                <option key={c.id} value={c.id}>
                  {c.name}
                </option>
              ))}
            </select>
            <button
              onClick={handleCheckHealth}
              disabled={checkingHealth}
              className="btn-secondary py-1.5 whitespace-nowrap shrink-0"
            >
              <RefreshCw className={`w-3.5 h-3.5 ${checkingHealth ? "animate-spin" : ""}`} />
              Cập nhật
            </button>
            <button
              onClick={() => setHealthCollapsed((v) => !v)}
              className="btn-secondary py-1.5 whitespace-nowrap shrink-0"
            >
              {healthCollapsed ? <ChevronDown className="w-3.5 h-3.5" /> : <ChevronUp className="w-3.5 h-3.5" />}
              {healthCollapsed ? "Mở rộng" : "Thu gọn"}
            </button>
          </div>
        </div>

        {!healthCollapsed && (
          healthCameras.length === 0 ? (
            <div className="text-center text-xs text-slate-400 py-3">
              Chưa có camera nào trong hệ thống.
            </div>
          ) : (
            <div className="grid grid-cols-1 md:grid-cols-2 xl:grid-cols-4 gap-2 text-xs">
              {healthCameras.map((c) => {
                const pr = probeMap[c.id];
                return (
                  <div
                    key={c.id}
                    className="p-2.5 rounded-xl bg-slate-50 dark:bg-slate-800/70 border border-slate-200/80 dark:border-slate-700 flex items-center justify-between gap-2"
                  >
                    <div className="min-w-0">
                      <div className="font-bold truncate">{c.name}</div>
                      <div className="text-[10px] text-slate-500">
                        {pr?.ok
                          ? `${pr.codec} · ${pr.width}×${pr.height} · ${pr.fps} FPS`
                          : `${c.ip}:${c.port} · ${c.ptz_supported ? "PTZ" : "Cố định"}`}
                      </div>
                    </div>
                    <span
                      className={`px-2 py-0.5 rounded-full text-[10px] font-bold ${
                        c.status === "online"
                          ? "bg-emerald-50 text-emerald-700"
                          : "bg-rose-50 text-rose-600"
                      }`}
                    >
                      {c.status === "online" ? "Online" : "Offline"}
                    </span>
                  </div>
                );
              })}
            </div>
          )
        )}
      </div>

      {/* Bottom Split: Saved Cameras & Saved NVRs */}
      <div className="grid grid-cols-1 xl:grid-cols-12 gap-3 flex-1">
        {/* Saved Cameras */}
        <div className="xl:col-span-8 glass-card p-4 flex flex-col gap-3">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex items-center gap-2">
              <h3 className="text-xs font-bold text-slate-800 dark:text-slate-100">
                Thiết bị đã lưu
              </h3>
              <span className="px-2 py-0.5 rounded-full bg-slate-100 dark:bg-slate-800 text-xs font-bold">
                {cameras.length}
              </span>
            </div>
            <div className="flex flex-wrap items-center gap-2">
              <button onClick={handleExportCsv} className="btn-secondary py-1.5">
                <Download className="w-3.5 h-3.5" />
                Xuất CSV
              </button>
              <label className="btn-secondary py-1.5 cursor-pointer">
                <Upload className="w-3.5 h-3.5" />
                Nhập CSV
                <input type="file" accept=".csv" onChange={handleImportCsv} className="hidden" />
              </label>
              <input
                value={search}
                onChange={(e) => setSearch(e.target.value)}
                placeholder="Tìm theo tên, IP, model..."
                className="input-base w-48 py-1.5"
              />
            </div>
          </div>

          <div className="flex flex-wrap items-center gap-2 p-2.5 rounded-xl bg-slate-50 dark:bg-slate-800/60 border border-slate-200/70 dark:border-slate-700 text-xs">
            <label className="flex items-center gap-1.5 font-medium text-slate-700 dark:text-slate-200">
              <input
                type="checkbox"
                checked={selectedIds.length > 0 && selectedIds.length === filteredCams.length}
                onChange={(e) =>
                  setSelectedIds(e.target.checked ? filteredCams.map((c) => c.id) : [])
                }
                className="accent-blue-600"
              />
              Chọn tất cả ({selectedIds.length})
            </label>
            <select
              value={bulkAction}
              onChange={(e) => setBulkAction(e.target.value)}
              className="input-base w-auto py-1"
            >
              <option value="sub">Chuyển luồng → Sub (SD)</option>
              <option value="main">Chuyển luồng → Main (HD)</option>
              <option value="rec_on">Bật ghi hình 24/7</option>
              <option value="rec_off">Tắt ghi hình</option>
              <option value="delete">Xóa thiết bị đã chọn</option>
            </select>
            <button
              onClick={handleBulkApply}
              disabled={selectedIds.length === 0}
              className="btn-primary py-1.5"
            >
              Áp dụng hàng loạt
            </button>
          </div>

          <div className="space-y-2 overflow-y-auto max-h-[340px]">
            {filteredCams.length === 0 ? (
              <div className="text-center text-xs text-slate-400 py-10">
                Chưa có thiết bị nào khớp từ khóa. Nhấn &ldquo;Thêm camera&rdquo; hoặc &ldquo;Tìm thiết bị&rdquo;.
              </div>
            ) : (
              filteredCams.map((c) => (
                <div
                  key={c.id}
                  className="p-3 rounded-xl bg-slate-50/80 dark:bg-slate-800/60 border border-slate-200/80 dark:border-slate-700 flex flex-wrap items-center justify-between gap-2 text-xs"
                >
                  <div className="flex items-center gap-2.5 min-w-0">
                    <input
                      type="checkbox"
                      checked={selectedIds.includes(c.id)}
                      onChange={(e) =>
                        setSelectedIds((prev) =>
                          e.target.checked ? [...prev, c.id] : prev.filter((x) => x !== c.id)
                        )
                      }
                      className="accent-blue-600"
                    />
                    <span
                      className={`w-2.5 h-2.5 rounded-full shrink-0 ${
                        c.status === "online" ? "bg-emerald-500" : "bg-slate-400"
                      }`}
                    />
                    <div className="min-w-0">
                      <div className="font-bold text-slate-800 dark:text-slate-100 truncate">
                        {c.name}{" "}
                        <span className="font-normal text-slate-400">
                          ({c.brand} · {c.model})
                        </span>
                      </div>
                      <div className="text-[11px] text-slate-500 truncate">
                        {c.ip}:{c.port} · Luồng: {c.stream_profile.toUpperCase()} ·{" "}
                        {c.ptz_supported ? "PTZ" : "Cố định"}
                        {c.onvif_pullpoint ? " · PullPoint" : ""} ·{" "}
                        {c.role === "gate_in"
                          ? "Cổng VÀO"
                          : c.role === "gate_out"
                          ? "Cổng RA"
                          : c.group_name}
                      </div>
                    </div>
                  </div>

                  <div className="flex items-center gap-1.5">
                    <button
                      onClick={() => openEditCam(c)}
                      className="btn-secondary py-1 px-2"
                      title="Sửa cấu hình camera"
                    >
                      <Pencil className="w-3.5 h-3.5" />
                      Sửa
                    </button>
                    <button
                      onClick={async () => {
                        await api.deleteCamera(c.id);
                        onRefresh();
                        onNotify(`Đã xóa camera ${c.name}`);
                      }}
                      className="btn-danger p-1.5"
                      title="Xóa camera"
                    >
                      <Trash2 className="w-3.5 h-3.5" />
                    </button>
                  </div>
                </div>
              ))
            )}
          </div>
        </div>

        {/* Saved NVRs */}
        <div className="xl:col-span-4 glass-card p-4 flex flex-col gap-3">
          <div className="flex items-center justify-between">
            <h3 className="text-xs font-bold text-slate-800 dark:text-slate-100">
              Đầu ghi và kênh đã lưu
            </h3>
            <span className="px-2 py-0.5 rounded-full bg-slate-100 dark:bg-slate-800 text-[11px] font-bold">
              {nvrs.length} đầu ghi
            </span>
          </div>

          <div className="space-y-2 flex-1 overflow-y-auto">
            {nvrs.length === 0 ? (
              <div className="text-center text-xs text-slate-400 py-10">
                Chưa có đầu ghi NVR/DVR nào. Nhấn &ldquo;Thêm đầu ghi NVR&rdquo; để tải và lưu kênh.
              </div>
            ) : (
              nvrs.map((n) => (
                <div
                  key={n.id}
                  className="p-3 rounded-xl bg-slate-50/90 dark:bg-slate-800/70 border border-slate-200 dark:border-slate-700 text-xs space-y-1.5"
                >
                  <div className="flex items-center justify-between">
                    <span className="font-bold text-slate-800 dark:text-slate-100">{n.name}</span>
                    <button
                      onClick={async () => {
                        await api.deleteNvr(n.id);
                        onRefresh();
                        onNotify(`Đã xóa đầu ghi ${n.name}`);
                      }}
                      className="text-rose-500 hover:text-rose-700"
                    >
                      <Trash2 className="w-3.5 h-3.5" />
                    </button>
                  </div>
                  <div className="text-[11px] text-slate-500">
                    {n.brand} · {n.host} (HTTP {n.http_port} / RTSP {n.rtsp_port} / SDK {n.server_port})
                  </div>
                  <div className="text-[10px] text-blue-600 dark:text-blue-400 font-semibold">
                    {n.channel_count} kênh con đã đồng bộ
                  </div>
                </div>
              ))
            )}
          </div>
        </div>
      </div>

      {/* Add / Edit Camera Modal */}
      {showAddCam && (
        <div className="fixed inset-0 z-50 bg-slate-950/50 backdrop-blur-sm flex items-center justify-center p-4">
          <div className="glass-card w-full max-w-2xl p-5 space-y-3.5 max-h-[92vh] overflow-y-auto text-xs">
            <div className="flex items-center justify-between">
              <h3 className="text-sm font-bold text-slate-800 dark:text-slate-100">
                {camForm.id ? "Cập nhật thông tin camera" : "Thêm camera mới"}
              </h3>
              <button onClick={() => setShowAddCam(false)} className="btn-secondary py-1 px-2.5">
                Đóng
              </button>
            </div>

            <div>
              <label className="block font-semibold text-slate-600 dark:text-slate-300 mb-1">
                Preset định dạng RTSP theo hãng
              </label>
              <select
                value={selectedPresetId}
                onChange={(e) => applyPreset(e.target.value)}
                className="input-base"
              >
                {RTSP_PRESETS.map((p) => (
                  <option key={p.id} value={p.id}>
                    {p.label}
                  </option>
                ))}
              </select>
            </div>

            <div className="grid grid-cols-2 gap-3">
              <div>
                <label className="block font-semibold text-slate-600 dark:text-slate-300 mb-1">
                  Tên camera
                </label>
                <input
                  value={camForm.name}
                  onChange={(e) => setCamForm({ ...camForm, name: e.target.value })}
                  placeholder="IMOU Phòng khách"
                  className="input-base"
                />
              </div>
              <div>
                <label className="block font-semibold text-slate-600 dark:text-slate-300 mb-1">
                  Địa chỉ IP
                </label>
                <input
                  value={camForm.ip}
                  onChange={(e) => setCamForm({ ...camForm, ip: e.target.value })}
                  placeholder="192.168.1.100"
                  className="input-base"
                />
              </div>

              <div>
                <label className="block font-semibold text-slate-600 dark:text-slate-300 mb-1">
                  Hãng camera
                </label>
                <select
                  value={camForm.brand}
                  onChange={(e) => setCamForm({ ...camForm, brand: e.target.value })}
                  className="input-base"
                >
                  {BRANDS.map((b) => (
                    <option key={b} value={b}>
                      {b}
                    </option>
                  ))}
                </select>
              </div>
              <div>
                <label className="block font-semibold text-slate-600 dark:text-slate-300 mb-1">
                  Cổng RTSP / ONVIF
                </label>
                <div className="grid grid-cols-2 gap-2">
                  <input
                    type="number"
                    value={camForm.port}
                    onChange={(e) => setCamForm({ ...camForm, port: Number(e.target.value) || 554 })}
                    className="input-base"
                  />
                  <input
                    type="number"
                    value={camForm.onvif_port}
                    onChange={(e) =>
                      setCamForm({ ...camForm, onvif_port: Number(e.target.value) || 80 })
                    }
                    className="input-base"
                  />
                </div>
              </div>

              <div>
                <label className="block font-semibold text-slate-600 dark:text-slate-300 mb-1">
                  Tài khoản RTSP
                </label>
                <input
                  value={camForm.username}
                  onChange={(e) => setCamForm({ ...camForm, username: e.target.value })}
                  className="input-base"
                />
              </div>
              <div>
                <label className="block font-semibold text-slate-600 dark:text-slate-300 mb-1">
                  Mật khẩu / Verification Code
                </label>
                <input
                  type="password"
                  value={camForm.password}
                  onChange={(e) => setCamForm({ ...camForm, password: e.target.value })}
                  placeholder={camForm.id ? "Để trống nếu giữ nguyên khi sửa" : "Nhập mật khẩu camera"}
                  className="input-base"
                />
              </div>

              <div>
                <label className="block font-semibold text-slate-600 dark:text-slate-300 mb-1">
                  Đường dẫn Main Stream (HD)
                </label>
                <input
                  value={camForm.main_path}
                  onChange={(e) => setCamForm({ ...camForm, main_path: e.target.value })}
                  className="input-base font-mono text-[11px]"
                />
              </div>
              <div>
                <label className="block font-semibold text-slate-600 dark:text-slate-300 mb-1">
                  Đường dẫn Sub Stream (SD)
                </label>
                <input
                  value={camForm.sub_path}
                  onChange={(e) => setCamForm({ ...camForm, sub_path: e.target.value })}
                  className="input-base font-mono text-[11px]"
                />
              </div>

              <div>
                <label className="block font-semibold text-slate-600 dark:text-slate-300 mb-1">
                  Giao thức điều khiển gốc (PTZ / Snapshot — không cần ONVIF)
                </label>
                <select
                  value={camForm.control_protocol}
                  onChange={(e) => setCamForm({ ...camForm, control_protocol: e.target.value })}
                  className="input-base"
                >
                  <option value="auto">Tự động theo hãng (ISAPI / Dahua CGI / Hi3510 → ONVIF)</option>
                  <option value="dahua_cgi">Dahua / KBVision / IMOU HTTP CGI (không cần ONVIF)</option>
                  <option value="hikvision_isapi">Hikvision / HiLook / EZVIZ ISAPI (không cần ONVIF)</option>
                  <option value="hi3510_cgi">Danale / Zesic / J-Tech / Hi3510 HTTP CGI</option>
                  <option value="dvrip">XMEye / iCSee / OEM DVRIP (TCP 34567 qua go2rtc)</option>
                  <option value="onvif">ONVIF SOAP (chuẩn mở)</option>
                </select>
              </div>
              <div>
                <label className="block font-semibold text-slate-600 dark:text-slate-300 mb-1">
                  Luồng mặc định khi mở
                </label>
                <select
                  value={camForm.stream_profile}
                  onChange={(e) => setCamForm({ ...camForm, stream_profile: e.target.value })}
                  className="input-base"
                >
                  <option value="sub">Sub Stream (SD · Tiết kiệm CPU)</option>
                  <option value="main">Main Stream (HD · Sắc nét)</option>
                </select>
              </div>
              <div>
                <label className="block font-semibold text-slate-600 dark:text-slate-300 mb-1">
                  {camForm.id ? "Mắt / Kênh số (CH)" : "Số mắt ống kính (Camera 1 / 2 / 3 mắt cùng 1 IP)"}
                </label>
                {camForm.id ? (
                  <select
                    value={camForm.channel}
                    onChange={(e) => {
                      const ch = Number(e.target.value) || 1;
                      const preset = RTSP_PRESETS.find((p) => p.id === selectedPresetId);
                      setCamForm((prev) => ({
                        ...prev,
                        channel: ch,
                        main_path: preset
                          ? adaptPathForChannel(preset.mainPath, ch, false)
                          : prev.main_path,
                        sub_path: preset
                          ? adaptPathForChannel(preset.subPath, ch, true)
                          : prev.sub_path,
                      }));
                    }}
                    className="input-base"
                  >
                    <option value={1}>Mắt 1 (CH1)</option>
                    <option value={2}>Mắt 2 (CH2)</option>
                    <option value={3}>Mắt 3 (CH3)</option>
                    <option value={4}>Mắt 4 (CH4)</option>
                  </select>
                ) : (
                  <select
                    value={lensCount}
                    onChange={(e) => setLensCount(Number(e.target.value) || 1)}
                    className="input-base"
                  >
                    <option value={1}>1 mắt tiêu chuẩn (CH1)</option>
                    <option value={2}>2 mắt cùng IP — tự tạo Mắt 1 + Mắt 2 (IMOU Dual / EZVIZ H9c / TandemVu)</option>
                    <option value={3}>3 mắt cùng IP — tự tạo Mắt 1 + Mắt 2 + Mắt 3</option>
                    <option value={4}>4 mắt cùng IP — tự tạo CH1–CH4 (Multi-sensor)</option>
                  </select>
                )}
              </div>
              <div>
                <label className="block font-semibold text-slate-600 dark:text-slate-300 mb-1">
                  Địa điểm (tùy chọn)
                </label>
                <select
                  value={camForm.group_name}
                  onChange={(e) => setCamForm({ ...camForm, group_name: e.target.value })}
                  className="input-base"
                >
                  <option value="Mặc định (LAN tại chỗ)">Mặc định (LAN tại chỗ)</option>
                  {sites.map((s) => (
                    <option key={s.id} value={s.name}>
                      {s.name} ({s.subnet})
                    </option>
                  ))}
                </select>
              </div>
            </div>

            <div className="space-y-1.5 pt-1">
              <label className="flex items-center gap-2 font-medium text-slate-700 dark:text-slate-200">
                <input
                  type="checkbox"
                  checked={camForm.ptz_supported}
                  onChange={(e) => setCamForm({ ...camForm, ptz_supported: e.target.checked })}
                  className="accent-blue-600"
                />
                Camera hỗ trợ điều khiển xoay quét PTZ
              </label>
              <label className="flex items-center gap-2 font-medium text-slate-700 dark:text-slate-200">
                <input
                  type="checkbox"
                  checked={camForm.onvif_pullpoint}
                  onChange={(e) => setCamForm({ ...camForm, onvif_pullpoint: e.target.checked })}
                  className="accent-blue-600"
                />
                Thu sự kiện gốc từ Camera ONVIF (PullPoint: Motion / Tamper / Vùng cấm)
              </label>
              <label className="flex items-center gap-2 font-medium text-slate-700 dark:text-slate-200">
                <input
                  type="checkbox"
                  checked={camForm.use_tcp}
                  onChange={(e) => setCamForm({ ...camForm, use_tcp: e.target.checked })}
                  className="accent-blue-600"
                />
                Ép truyền tải RTSP over TCP (chống vỡ hình qua Wi-Fi / VPN)
              </label>
            </div>

            <div>
              <label className="block font-semibold text-slate-600 dark:text-slate-300 mb-1">
                Vai trò Bãi xe Mini (LPR Vào – Ra)
              </label>
              <select
                value={camForm.role}
                onChange={(e) => setCamForm({ ...camForm, role: e.target.value })}
                className="input-base"
              >
                <option value="normal">Không gắn cổng bãi xe</option>
                <option value="gate_in">Cổng VÀO (Entry LPR)</option>
                <option value="gate_out">Cổng RA (Exit LPR + Tính phí)</option>
              </select>
            </div>

            {autoProbeRes && (
              <div
                className={`p-3 rounded-xl text-xs border ${
                  autoProbeRes.ok
                    ? "bg-blue-50 dark:bg-blue-950/40 border-blue-200 dark:border-blue-800 text-blue-800 dark:text-blue-200"
                    : "bg-amber-50 dark:bg-amber-950/40 border-amber-200 dark:border-amber-800 text-amber-800 dark:text-amber-200"
                }`}
              >
                <div className="font-bold flex items-center gap-1.5">
                  <Sparkles className="w-3.5 h-3.5" />
                  {autoProbeRes.ok
                    ? `Đã nhận diện gốc: ${autoProbeRes.detected_protocol} (${autoProbeRes.detected_brand}${
                        autoProbeRes.detected_model ? ` · ${autoProbeRes.detected_model}` : ""
                      })`
                    : "Chưa dò được luồng tự động"}
                </div>
                <div className="text-[11px] mt-0.5">{autoProbeRes.message}</div>
              </div>
            )}

            {probeRes && (
              <div
                className={`p-3 rounded-xl text-xs border ${
                  probeRes.ok
                    ? "bg-emerald-50 border-emerald-200 text-emerald-800"
                    : "bg-rose-50 border-rose-200 text-rose-700"
                }`}
              >
                <div className="font-bold">{probeRes.message}</div>
                {probeRes.ok && (
                  <div className="text-[11px] mt-0.5">
                    Codec: {probeRes.codec} · {probeRes.width}×{probeRes.height} · {probeRes.fps} FPS
                    {probeRes.bitrate_kbps > 0 ? ` · ${probeRes.bitrate_kbps} kbps` : ""}
                  </div>
                )}
              </div>
            )}

            <div className="flex flex-wrap justify-between items-center gap-2 pt-2 border-t border-slate-200/70 dark:border-slate-800">
              <button
                onClick={handleAutoProbe}
                disabled={autoProbing}
                className="btn-secondary text-blue-700 dark:text-blue-300 border-blue-200 dark:border-blue-800"
                title="Tự dò ISAPI, Dahua CGI, Hi3510 CGI, DVRIP 34567 và đường dẫn RTSP không cần ONVIF"
              >
                <Sparkles className="w-3.5 h-3.5" />
                {autoProbing ? "Đang dò giao thức..." : "Tự dò giao thức (Không cần ONVIF)"}
              </button>
              <div className="flex gap-2">
                <button onClick={handleProbe} disabled={probing} className="btn-secondary">
                  <Wifi className="w-3.5 h-3.5" />
                  {probing ? "Đang thử kết nối..." : "Thử kết nối"}
                </button>
                <button onClick={handleSaveCam} className="btn-primary">
                  Lưu camera
                </button>
              </div>
            </div>
          </div>
        </div>
      )}

      {/* Batch Add Discovered Cameras Modal */}
      {showBatchAdd && (
        <div className="fixed inset-0 z-50 bg-slate-950/50 backdrop-blur-sm flex items-center justify-center p-4">
          <div className="glass-card w-full max-w-lg p-5 space-y-4 text-xs">
            <div className="flex items-center justify-between">
              <h3 className="text-sm font-bold text-slate-800 dark:text-slate-100">
                Thêm hàng loạt Camera từ mạng LAN
              </h3>
              <button onClick={() => setShowBatchAdd(false)} className="text-slate-400">
                <X className="w-4 h-4" />
              </button>
            </div>

            <div className="grid grid-cols-2 gap-3">
              <div>
                <label className="block font-semibold mb-1">Tài khoản chung</label>
                <input
                  value={batchUser}
                  onChange={(e) => setBatchUser(e.target.value)}
                  className="input-base"
                />
              </div>
              <div>
                <label className="block font-semibold mb-1">Mật khẩu chung</label>
                <input
                  type="password"
                  value={batchPass}
                  onChange={(e) => setBatchPass(e.target.value)}
                  placeholder="Nhập mật khẩu camera"
                  className="input-base"
                />
              </div>
            </div>

            <div className="max-h-52 overflow-y-auto space-y-1.5 border border-slate-200 dark:border-slate-700 rounded-xl p-2">
              {discovered.map((d) => {
                const checked = batchSelectedIps.includes(d.ip);
                return (
                  <label
                    key={d.ip}
                    className="flex items-center justify-between p-2 rounded-lg bg-slate-50 dark:bg-slate-800 cursor-pointer"
                  >
                    <span className="flex items-center gap-2">
                      <input
                        type="checkbox"
                        checked={checked}
                        onChange={(e) =>
                          setBatchSelectedIps((prev) =>
                            e.target.checked ? [...prev, d.ip] : prev.filter((x) => x !== d.ip)
                          )
                        }
                        className="accent-blue-600"
                      />
                      <strong>{d.ip}</strong> ({d.brand} · {d.model})
                    </span>
                    <span className="text-[10px] text-slate-400">
                      {d.already_saved ? "Đã lưu" : "Mới"}
                    </span>
                  </label>
                );
              })}
            </div>

            <div className="flex justify-end gap-2">
              <button onClick={() => setShowBatchAdd(false)} className="btn-secondary">
                Hủy
              </button>
              <button onClick={handleConfirmBatchAdd} className="btn-primary">
                Thêm {batchSelectedIps.length} camera đã chọn
              </button>
            </div>
          </div>
        </div>
      )}

      {/* Add NVR / DDNS Modal */}
      {showAddNvr && (
        <div className="fixed inset-0 z-50 bg-slate-950/50 backdrop-blur-sm flex items-center justify-center p-4">
          <div className="glass-card w-full max-w-lg p-5 space-y-4">
            <div className="flex items-center justify-between">
              <h3 className="text-sm font-bold text-slate-800 dark:text-slate-100">
                {nvrModalMode === "ddns"
                  ? "Thêm Đầu ghi NVR qua Tên miền DDNS Từ xa"
                  : "Thêm Đầu ghi NVR / DVR (LAN)"}
              </h3>
              <button onClick={() => setShowAddNvr(false)} className="text-slate-400">
                <X className="w-4 h-4" />
              </button>
            </div>
            <div className="grid grid-cols-2 gap-3 text-xs">
              <div>
                <label className="block font-semibold mb-1">Tên đầu ghi *</label>
                <input
                  value={nvrForm.name}
                  onChange={(e) => setNvrForm({ ...nvrForm, name: e.target.value })}
                  className="input-base"
                />
              </div>
              <div>
                <label className="block font-semibold mb-1">Hãng đầu ghi</label>
                <select
                  value={nvrForm.brand}
                  onChange={(e) =>
                    setNvrForm({
                      ...nvrForm,
                      brand: e.target.value,
                      server_port: e.target.value === "Dahua" ? 37777 : 8000,
                    })
                  }
                  className="input-base"
                >
                  <option value="Hikvision">Hikvision</option>
                  <option value="Dahua">Dahua</option>
                  <option value="KBVision">KBVision</option>
                  <option value="Uniview">Uniview</option>
                </select>
              </div>
              <div>
                <label className="block font-semibold mb-1">
                  {nvrModalMode === "ddns" ? "Tên miền DDNS *" : "IP LAN đầu ghi *"}
                </label>
                <input
                  value={nvrForm.host}
                  onChange={(e) => setNvrForm({ ...nvrForm, host: e.target.value })}
                  placeholder={nvrModalMode === "ddns" ? "tenmien.cameraddns.net" : "192.168.1.200"}
                  className="input-base"
                />
              </div>
              <div>
                <label className="block font-semibold mb-1">Số kênh (1–64)</label>
                <input
                  type="number"
                  min={1}
                  max={64}
                  value={nvrForm.channel_count}
                  onChange={(e) =>
                    setNvrForm({ ...nvrForm, channel_count: Number(e.target.value) || 8 })
                  }
                  className="input-base"
                />
              </div>
              <div className="col-span-2 grid grid-cols-3 gap-2">
                <div>
                  <label className="block font-semibold mb-1">HTTP Port</label>
                  <input
                    type="number"
                    value={nvrForm.http_port}
                    onChange={(e) =>
                      setNvrForm({ ...nvrForm, http_port: Number(e.target.value) || 80 })
                    }
                    className="input-base"
                  />
                </div>
                <div>
                  <label className="block font-semibold mb-1">RTSP Port</label>
                  <input
                    type="number"
                    value={nvrForm.rtsp_port}
                    onChange={(e) =>
                      setNvrForm({ ...nvrForm, rtsp_port: Number(e.target.value) || 554 })
                    }
                    className="input-base"
                  />
                </div>
                <div>
                  <label className="block font-semibold mb-1">Server/SDK Port</label>
                  <input
                    type="number"
                    value={nvrForm.server_port}
                    onChange={(e) =>
                      setNvrForm({ ...nvrForm, server_port: Number(e.target.value) || 8000 })
                    }
                    className="input-base"
                  />
                </div>
              </div>
              <div>
                <label className="block font-semibold mb-1">Tài khoản</label>
                <input
                  value={nvrForm.username}
                  onChange={(e) => setNvrForm({ ...nvrForm, username: e.target.value })}
                  className="input-base"
                />
              </div>
              <div>
                <label className="block font-semibold mb-1">Mật khẩu</label>
                <input
                  type="password"
                  value={nvrForm.password}
                  onChange={(e) => setNvrForm({ ...nvrForm, password: e.target.value })}
                  className="input-base"
                />
              </div>
            </div>
            <div className="flex justify-end gap-2 pt-2">
              <button onClick={() => setShowAddNvr(false)} className="btn-secondary">
                Hủy
              </button>
              <button onClick={handleSaveNvr} className="btn-primary">
                Tải kênh &amp; Lưu đầu ghi
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
};
