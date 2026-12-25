import React, { useEffect, useMemo, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import {
  Activity,
  CheckCircle2,
  Cpu,
  Download,
  Film,
  FolderOpen,
  MonitorPlay,
  Plug,
  Puzzle,
  RefreshCw,
  ShieldCheck,
  Trash2,
  Upload,
  Zap,
} from "lucide-react";
import { api, isTauri } from "../api";
import type {
  AppSettings,
  BinaryStatus,
  ExternalDriverInfo,
  LocalAiPluginStatus,
  PluginHealthResult,
} from "../types";

interface PluginsViewProps {
  binaries: BinaryStatus | null;
  settings: AppSettings;
  onSaveSettings: (s: AppSettings) => Promise<void> | void;
  onRefresh: () => void;
  onNotify: (msg: string) => void;
}

interface DriverCatalogItem {
  id: string;
  name: string;
  brands: string[];
  license: string;
  desc: string;
  executableStem: string;
  requiresVendorSdk?: boolean;
  isBuiltin?: boolean;
}

const BUILTIN_DRIVER_CATALOG: DriverCatalogItem[] = [
  {
    id: "tapo-klap",
    name: "TP-Link Tapo KLAP (Community Driver)",
    brands: ["Tapo", "TP-Link"],
    license: "GPLv3 Clean Bridge (Tách ngoài lõi)",
    desc: "Cầu nối JSON-RPC 2.0 đa nền tảng cho camera TP-Link Tapo (PTZ, Privacy Mode, sự kiện). Cài 1 chạm tự khớp OS.",
    executableStem: "tapo-driver",
    isBuiltin: true,
  },
  {
    id: "hikvision-sdk-bridge",
    name: "Hikvision HCNetSDK Bridge (P2P / Native)",
    brands: ["Hikvision", "HiLook"],
    license: "GPLv3 Clean Bridge (Không kèm DLL hãng)",
    desc: "Cầu nối đa nền tảng tự nhận HCNetSDK.dll (Windows) hoặc libhcnetsdk.so (Linux) do người dùng đặt vào thư mục sdk/hikvision/.",
    executableStem: "hik-sdk-worker",
    requiresVendorSdk: true,
    isBuiltin: true,
  },
  {
    id: "dahua-sdk-bridge",
    name: "Dahua / IMOU / KBVision NetSDK Bridge",
    brands: ["Dahua", "IMOU", "KBVision"],
    license: "GPLv3 Clean Bridge (Không kèm DLL hãng)",
    desc: "Cầu nối đa nền tảng tự nhận dhnetsdk.dll (Windows) hoặc libdhnetsdk.so (Linux) do người dùng đặt vào thư mục sdk/dahua/.",
    executableStem: "dahua-sdk-worker",
    requiresVendorSdk: true,
    isBuiltin: true,
  },
  {
    id: "danale-ezviz-p2p-bridge",
    name: "Danale / Zesic / EZVIZ P2P Sidecar Bridge",
    brands: ["Danale", "Zesic", "EZVIZ"],
    license: "GPLv3 Clean Bridge (Tách ly tiến trình)",
    desc: "Khung tích hợp P2P đa nền tảng cho dòng camera không mở cổng LAN, chạy độc lập qua JSON-RPC 2.0.",
    executableStem: "p2p-bridge",
    isBuiltin: true,
  },
];

export const PluginsView: React.FC<PluginsViewProps> = ({
  binaries,
  settings,
  onSaveSettings,
  onRefresh,
  onNotify,
}) => {
  const [aiPlugin, setAiPlugin] = useState<LocalAiPluginStatus | null>(null);
  const [drivers, setDrivers] = useState<ExternalDriverInfo[]>([]);
  const [osArch, setOsArch] = useState<string>("windows-x64");
  const [installingAi, setInstallingAi] = useState(false);
  const [aiProgress, setAiProgress] = useState<{ percent: number; message: string } | null>(null);
  const [installingGo2rtc, setInstallingGo2rtc] = useState(false);
  const [installingMpv, setInstallingMpv] = useState(false);
  const [mpvProgress, setMpvProgress] = useState<{ percent: number; message: string } | null>(null);
  const [installingDriverId, setInstallingDriverId] = useState<string | null>(null);
  const [healthMap, setHealthMap] = useState<Record<string, PluginHealthResult>>({});
  const [checkingMap, setCheckingMap] = useState<Record<string, boolean>>({});
  const [releaseBaseUrl, setReleaseBaseUrl] = useState<string>(
    () => localStorage.getItem("cctv_driver_release_url") || ""
  );

  const isWin = osArch.startsWith("windows");
  const osBin = (stem: string) => (isWin ? `${stem}.exe` : stem);
  const hevcMode = settings.hevc_mode === "native_mpv" ? "native_mpv" : "gpu_transcode";

  const runHealthCheck = async (
    kind: "media" | "driver",
    id: string,
    silent = false
  ) => {
    setCheckingMap((prev) => ({ ...prev, [id]: true }));
    try {
      const res =
        kind === "media"
          ? await api.testMediaTool(id as "go2rtc" | "ffmpeg" | "local_ai" | "mpv")
          : await api.testExternalDriver(id);
      setHealthMap((prev) => ({ ...prev, [id]: res }));
      if (!silent) {
        onNotify(res.ok ? `Kiểm tra thành công: ${res.message}` : `Kiểm tra lỗi: ${res.message}`);
      }
    } catch (e) {
      const errRes: PluginHealthResult = {
        id,
        ok: false,
        sdk_ready: false,
        message: String(e),
      };
      setHealthMap((prev) => ({ ...prev, [id]: errRes }));
      if (!silent) onNotify(`Lỗi kiểm tra ${id}: ${String(e)}`);
    } finally {
      setCheckingMap((prev) => ({ ...prev, [id]: false }));
    }
  };

  const loadAll = async () => {
    const [aiSt, drvList, arch] = await Promise.all([
      api.getLocalAiPluginStatus().catch(() => null),
      api.listExternalDrivers().catch(() => []),
      api.getOsArchTag().catch(() => "windows-x64"),
    ]);
    if (aiSt) setAiPlugin(aiSt);
    setDrivers(drvList);
    if (arch) setOsArch(arch);
    onRefresh();

    // Auto live-check installed components so healthy ones immediately show "Đang hoạt động"
    if (aiSt?.installed) void runHealthCheck("media", "local_ai", true);
    void runHealthCheck("media", "go2rtc", true);
    void runHealthCheck("media", "ffmpeg", true);
    void runHealthCheck("media", "mpv", true);
    for (const d of drvList) {
      if (d.ready) {
        void runHealthCheck("driver", d.id, true);
      }
    }
  };

  useEffect(() => {
    loadAll();
    if (!isTauri()) return;
    let unlistenAi: (() => void) | null = null;
    let unlistenMpv: (() => void) | null = null;
    listen<{ percent: number; message: string }>("ai-plugin-progress", (ev) => {
      setAiProgress(ev.payload);
    }).then((u) => {
      unlistenAi = u;
    });
    listen<{ percent: number; message: string }>("mpv-plugin-progress", (ev) => {
      setMpvProgress(ev.payload);
    }).then((u) => {
      unlistenMpv = u;
    });
    return () => {
      if (unlistenAi) unlistenAi();
      if (unlistenMpv) unlistenMpv();
    };
  }, []);

  // Merge built-in clean bridges + any custom imported manifests into ONE unified list
  const unifiedDrivers = useMemo(() => {
    const map = new Map<
      string,
      { catalog: DriverCatalogItem; installed?: ExternalDriverInfo }
    >();
    for (const item of BUILTIN_DRIVER_CATALOG) {
      map.set(item.id, { catalog: item });
    }
    for (const drv of drivers) {
      const existing = map.get(drv.id);
      if (existing) {
        existing.installed = drv;
      } else {
        map.set(drv.id, {
          catalog: {
            id: drv.id,
            name: drv.name,
            brands: drv.brands,
            license: drv.license || "Third-party",
            desc: drv.description || "Driver plugin giao thức ngoài do người dùng nhập manifest.",
            executableStem: drv.executable,
            isBuiltin: false,
          },
          installed: drv,
        });
      }
    }
    return Array.from(map.values());
  }, [drivers]);

  const handleInstallLocalAi = async () => {
    setInstallingAi(true);
    setAiProgress({ percent: 5, message: "Đang kết nối tải Plugin AI Cục bộ..." });
    try {
      const st = await api.installLocalAiPlugin();
      setAiPlugin(st);
      onNotify("Đã tải và cài đặt Plugin AI Cục bộ (YOLOX Nano + MediaPipe Pose 33 khớp)!");
      void runHealthCheck("media", "local_ai", true);
    } catch (e) {
      onNotify(`Lỗi cài Plugin AI: ${String(e)}`);
    } finally {
      setInstallingAi(false);
    }
  };

  const handleUninstallLocalAi = async () => {
    try {
      const st = await api.uninstallLocalAiPlugin();
      setAiPlugin(st);
      setHealthMap((prev) => {
        const next = { ...prev };
        delete next["local_ai"];
        return next;
      });
      onNotify("Đã gỡ bỏ Plugin AI Cục bộ");
    } catch (e) {
      onNotify(String(e));
    }
  };

  const handleInstallGo2rtc = async () => {
    setInstallingGo2rtc(true);
    onNotify("Đang tải go2rtc (MIT) mới nhất từ GitHub Releases...");
    try {
      const msg = await api.installGo2rtcPlugin();
      onNotify(msg);
      await loadAll();
    } catch (e) {
      onNotify(`Lỗi tải go2rtc: ${String(e)}`);
    } finally {
      setInstallingGo2rtc(false);
    }
  };

  const handleInstallMpv = async () => {
    setInstallingMpv(true);
    setMpvProgress({ percent: 5, message: "Đang kết nối tải Native GPU Player (mpv)..." });
    try {
      const msg = await api.installMpvPlugin();
      onNotify(msg);
      await loadAll();
    } catch (e) {
      onNotify(`Lỗi cài đặt mpv: ${String(e)}`);
    } finally {
      setInstallingMpv(false);
    }
  };

  const handleSwitchHevcMode = async (mode: "gpu_transcode" | "native_mpv") => {
    if (mode === "native_mpv" && !binaries?.mpv_path) {
      onNotify("Chưa cài đặt mpv — hãy bấm 'Tải & Cài đặt mpv tự động' trước khi bật Hướng 2.");
      return;
    }
    await onSaveSettings({ ...settings, hevc_mode: mode });
    onNotify(
      mode === "native_mpv"
        ? "Đã bật Hướng 2: Native GPU Player (mpv · 0% chuyển mã) — nút Native H.265 Wall đã sẵn sàng trong tab Giám sát!"
        : "Đã chuyển về Hướng 1 (Mặc định): FFmpeg Đa-GPU (CUDA / QSV / AMF / DXVA2)."
    );
  };

  const handleUninstallMedia = async (name: string) => {
    try {
      const msg = await api.uninstallMediaBin(name);
      onNotify(msg);
      await loadAll();
    } catch (e) {
      onNotify(String(e));
    }
  };

  const handleImportManifest = (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (!file) return;
    const reader = new FileReader();
    reader.onload = async () => {
      try {
        const msg = await api.importExternalDriverManifest(String(reader.result || ""));
        onNotify(msg);
        await loadAll();
      } catch (err) {
        onNotify(String(err));
      }
    };
    reader.readAsText(file);
    e.target.value = "";
  };

  const handleInstallDriverPlugin = async (pluginId: string) => {
    setInstallingDriverId(pluginId);
    try {
      const url = releaseBaseUrl.trim();
      if (url) localStorage.setItem("cctv_driver_release_url", url);
      else localStorage.removeItem("cctv_driver_release_url");
      const msg = await api.installDriverPlugin(pluginId, url || null);
      onNotify(msg);
      await loadAll();
    } catch (e) {
      onNotify(`Lỗi cài đặt plugin: ${String(e)}`);
    } finally {
      setInstallingDriverId(null);
    }
  };

  const handleDeleteDriver = async (id: string) => {
    try {
      const msg = await api.deleteExternalDriver(id);
      setHealthMap((prev) => {
        const next = { ...prev };
        delete next[id];
        return next;
      });
      onNotify(msg);
      await loadAll();
    } catch (e) {
      onNotify(String(e));
    }
  };

  const renderStatusPill = (
    id: string,
    isPresent: boolean,
    kind: "media" | "driver",
    extraHint?: string
  ) => {
    const checking = !!checkingMap[id];
    const health = healthMap[id];
    if (!isPresent) {
      return (
        <span className="px-2.5 py-0.5 rounded-full text-[10px] font-bold bg-slate-100 dark:bg-slate-800 text-slate-500 dark:text-slate-400">
          Chưa cài
        </span>
      );
    }
    const isOk = health?.ok === true;
    const isErr = health && !health.ok;
    const label = checking
      ? "Đang kiểm tra..."
      : isOk
        ? "Đang hoạt động"
        : isErr
          ? "Lỗi · Kiểm tra lại"
          : "Sẵn sàng · Kiểm tra";

    return (
      <button
        type="button"
        onClick={() => runHealthCheck(kind, id, false)}
        disabled={checking}
        title={
          health?.message
            ? `${health.message}${extraHint ? ` (${extraHint})` : ""} — Bấm để kiểm tra lại`
            : "Bấm để kiểm tra tình trạng hoạt động thực tế"
        }
        className={`inline-flex items-center gap-1 px-2.5 py-0.5 rounded-full text-[10px] font-bold border transition cursor-pointer ${
          isOk
            ? "bg-emerald-50 dark:bg-emerald-950/60 text-emerald-700 dark:text-emerald-300 border-emerald-200 dark:border-emerald-800 hover:bg-emerald-100 dark:hover:bg-emerald-900/60"
            : isErr
              ? "bg-rose-50 dark:bg-rose-950/60 text-rose-700 dark:text-rose-300 border-rose-200 dark:border-rose-800 hover:bg-rose-100"
              : "bg-blue-50 dark:bg-blue-950/60 text-blue-700 dark:text-blue-300 border-blue-200 dark:border-blue-800 hover:bg-blue-100"
        }`}
      >
        <Activity className={`w-3 h-3 ${checking ? "animate-spin" : ""}`} />
        {label}
      </button>
    );
  };

  const installedDriverCount = drivers.filter((d) => d.ready).length;

  return (
    <div className="h-full flex flex-col gap-3 p-4 overflow-y-auto text-xs">
      {/* Header + Legal Compliance Banner */}
      <div className="glass-card p-4 space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div>
            <h2 className="text-sm font-bold text-slate-800 dark:text-slate-100 flex items-center gap-2">
              <Puzzle className="w-4 h-4 text-blue-600" />
              Trung tâm Quản lý Plugin &amp; Thành phần Mở rộng (Opt-in · Tách ly Pháp lý)
            </h2>
            <p className="text-xs text-slate-500 dark:text-slate-400">
              Cài đặt, gỡ bỏ và kiểm tra hoạt động thực tế cho Plugin AI Cục bộ, Công cụ Media và Driver giao thức ngoài (JSON-RPC 2.0).
            </p>
          </div>
          <div className="flex items-center gap-2">
            <span className="px-2.5 py-1 rounded-full bg-slate-100 dark:bg-slate-800 border border-slate-200 dark:border-slate-700 font-mono text-[11px] font-semibold text-slate-700 dark:text-slate-200">
              OS: {osArch}
            </span>
            <button onClick={loadAll} className="btn-secondary">
              <RefreshCw className="w-3.5 h-3.5" />
              Kiểm tra tất cả
            </button>
          </div>
        </div>

        <div className="p-3 rounded-xl bg-blue-50/80 dark:bg-blue-950/40 border border-blue-200/80 dark:border-blue-800 flex items-start gap-2.5 text-[11px] text-blue-800 dark:text-blue-200">
          <ShieldCheck className="w-4 h-4 shrink-0 mt-0.5 text-blue-600 dark:text-blue-400" />
          <div>
            <strong>Kiến trúc tách ly bản quyền (GPLv3 Clean Core):</strong> Phần lõi CCTV Manager{" "}
            <b>không đóng gói</b> mô hình AI nặng hay SDK độc quyền của hãng camera. Mọi thành phần chỉ cài khi bạn chủ động nhấn <b>Cài đặt</b>; bấm trực tiếp vào nhãn trạng thái để kiểm tra hoạt động thực tế. Xem danh mục tên các bộ SDK hãng trong tab <b>Tài liệu</b>.
          </div>
        </div>
      </div>

      {/* Section 1: Optional Local AI Plugin */}
      <div className="glass-card p-4 space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <Cpu className="w-4 h-4 text-indigo-600 dark:text-indigo-400" />
            <div>
              <h3 className="font-bold text-slate-800 dark:text-slate-100">
                1. Plugin AI Cục bộ (YOLOX Nano GPU DirectML + MediaPipe Pose 33 khớp)
              </h3>
              <p className="text-[11px] text-slate-500 dark:text-slate-400">
                Nhận diện Người / Phương tiện &amp; phát hiện Té ngã ngay trên máy tính không tốn phí Cloud. Dung lượng tải ~9.2 MB (Apache-2.0).
              </p>
            </div>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            {renderStatusPill("local_ai", !!aiPlugin?.installed, "media")}
            {!aiPlugin?.installed ? (
              <button
                onClick={handleInstallLocalAi}
                disabled={installingAi}
                className="btn-primary"
              >
                <Download className="w-3.5 h-3.5" />
                {installingAi ? "Đang tải về..." : "Tải & Cài đặt Plugin AI"}
              </button>
            ) : (
              <>
                <span className="inline-flex items-center gap-1 px-2.5 py-1 rounded-lg bg-emerald-50 dark:bg-emerald-950/50 text-emerald-700 dark:text-emerald-300 border border-emerald-200 dark:border-emerald-800 font-semibold text-[11px]">
                  <CheckCircle2 className="w-3.5 h-3.5" />
                  Đã cài đặt
                </span>
                <button
                  onClick={() => api.openLocalAiPluginFolder().catch(() => {})}
                  className="btn-secondary"
                >
                  <FolderOpen className="w-3.5 h-3.5" />
                  Thư mục Plugin
                </button>
                <button onClick={handleUninstallLocalAi} className="btn-danger">
                  <Trash2 className="w-3.5 h-3.5" />
                  Gỡ Plugin AI
                </button>
              </>
            )}
          </div>
        </div>

        <div className="grid grid-cols-1 md:grid-cols-3 gap-2.5 text-[11px]">
          <div className="p-2.5 rounded-xl bg-slate-50 dark:bg-slate-800/70 border border-slate-200/70 dark:border-slate-700">
            <div className="text-slate-400">Mô hình YOLOX Nano (Người &amp; Xe)</div>
            <div className="font-bold text-slate-800 dark:text-slate-100 mt-0.5">
              {aiPlugin?.yolox_ready
                ? `Sẵn sàng (${aiPlugin.yolox_size_mb.toFixed(1)} MB)`
                : "Chưa tải"}
            </div>
          </div>
          <div className="p-2.5 rounded-xl bg-slate-50 dark:bg-slate-800/70 border border-slate-200/70 dark:border-slate-700">
            <div className="text-slate-400">MediaPipe Pose (33 khớp té ngã)</div>
            <div className="font-bold text-slate-800 dark:text-slate-100 mt-0.5">
              {aiPlugin?.pose_ready
                ? `Sẵn sàng (${aiPlugin.pose_size_mb.toFixed(1)} MB)`
                : "Chưa tải"}
            </div>
          </div>
          <div className="p-2.5 rounded-xl bg-slate-50 dark:bg-slate-800/70 border border-slate-200/70 dark:border-slate-700">
            <div className="text-slate-400">Bộ thực thi (Worker)</div>
            <div className="font-bold text-slate-800 dark:text-slate-100 mt-0.5">
              {aiPlugin?.provider || "Chưa cài đặt"}
            </div>
          </div>
        </div>

        {installingAi && aiProgress && (
          <div className="space-y-1">
            <div className="flex justify-between text-[11px] text-blue-600 dark:text-blue-300 font-semibold">
              <span>{aiProgress.message}</span>
              <span>{aiProgress.percent}%</span>
            </div>
            <div className="w-full h-2 rounded-full bg-slate-200 dark:bg-slate-800 overflow-hidden">
              <div
                className="h-full bg-blue-600 transition-all duration-300"
                style={{ width: `${aiProgress.percent}%` }}
              />
            </div>
          </div>
        )}
      </div>

      {/* Section 2: External Media Tools (go2rtc & FFmpeg) */}
      <div className="glass-card p-4 space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <Film className="w-4 h-4 text-emerald-600" />
            <div>
              <h3 className="font-bold text-slate-800 dark:text-slate-100">
                2. Công cụ Media Mở rộng (Tách ngoài mã nguồn — đặt trong bin/)
              </h3>
              <p className="text-[11px] text-slate-500 dark:text-slate-400">
                Tiến trình phụ trợ phát WebRTC/MSE/DVRIP (`go2rtc`) và ghi hình fMP4 / cắt clip (`FFmpeg`). Bấm vào nhãn trạng thái để kiểm tra sống.
              </p>
            </div>
          </div>
          <button
            onClick={() => api.openMediaBinFolder().catch(() => {})}
            className="btn-secondary"
          >
            <FolderOpen className="w-3.5 h-3.5" />
            Mở thư mục bin/
          </button>
        </div>

        <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
          {/* go2rtc */}
          <div className="p-3.5 rounded-xl bg-slate-50 dark:bg-slate-800/70 border border-slate-200/80 dark:border-slate-700 flex flex-col justify-between gap-2.5">
            <div>
              <div className="flex items-center justify-between gap-2">
                <span className="font-bold text-slate-800 dark:text-slate-100">
                  go2rtc Media Server{" "}
                  {binaries?.go2rtc_version && (
                    <span className="font-mono text-[10px] text-blue-600 dark:text-blue-400">
                      {binaries.go2rtc_version}
                    </span>
                  )}{" "}
                  <span className="text-[10px] text-slate-400">(MIT)</span>
                </span>
                {renderStatusPill("go2rtc", !!binaries?.go2rtc_path, "media")}
              </div>
              <div className="text-[11px] text-slate-500 mt-1 truncate" title={binaries?.go2rtc_path || ""}>
                {binaries?.go2rtc_path || `Chưa tìm thấy ${osBin("go2rtc")}`}
              </div>
            </div>
            <div className="flex flex-wrap items-center gap-1.5">
              {binaries?.go2rtc_path && (
                <span className="inline-flex items-center gap-1 px-2 py-1 rounded-lg bg-emerald-50 dark:bg-emerald-950/50 text-emerald-700 dark:text-emerald-300 border border-emerald-200 dark:border-emerald-800 font-semibold text-[11px]">
                  <CheckCircle2 className="w-3 h-3" />
                  Đã cài đặt
                </span>
              )}
              <button
                onClick={handleInstallGo2rtc}
                disabled={installingGo2rtc}
                className="btn-primary py-1"
              >
                <Download className="w-3 h-3" />
                {installingGo2rtc ? "Đang tải..." : binaries?.go2rtc_path ? "Cập nhật go2rtc" : "Tải & Cài go2rtc"}
              </button>
              {binaries?.go2rtc_path && (
                <button
                  onClick={() => handleUninstallMedia(osBin("go2rtc"))}
                  className="btn-danger py-1"
                >
                  <Trash2 className="w-3 h-3" />
                  Gỡ bỏ
                </button>
              )}
            </div>
          </div>

          {/* FFmpeg / FFprobe */}
          <div className="p-3.5 rounded-xl bg-slate-50 dark:bg-slate-800/70 border border-slate-200/80 dark:border-slate-700 flex flex-col justify-between gap-2.5">
            <div>
              <div className="flex items-center justify-between gap-2">
                <span className="font-bold text-slate-800 dark:text-slate-100">
                  FFmpeg &amp; FFprobe <span className="text-[10px] text-slate-400">(LGPL / GPLv3)</span>
                </span>
                {renderStatusPill("ffmpeg", !!binaries?.ffmpeg_path, "media")}
              </div>
              <div className="text-[11px] text-slate-500 mt-1 truncate" title={binaries?.ffmpeg_path || ""}>
                {binaries?.ffmpeg_path || `Đặt ${osBin("ffmpeg")} & ${osBin("ffprobe")} vào thư mục bin/ (xem hướng dẫn trong tab Tài liệu)`}
              </div>
            </div>
            <div className="flex flex-wrap items-center gap-1.5">
              {binaries?.ffmpeg_path && (
                <>
                  <span className="inline-flex items-center gap-1 px-2 py-1 rounded-lg bg-emerald-50 dark:bg-emerald-950/50 text-emerald-700 dark:text-emerald-300 border border-emerald-200 dark:border-emerald-800 font-semibold text-[11px]">
                    <CheckCircle2 className="w-3 h-3" />
                    Đã cài đặt
                  </span>
                  <button
                    onClick={() => handleUninstallMedia(osBin("ffmpeg"))}
                    className="btn-danger py-1"
                  >
                    <Trash2 className="w-3 h-3" />
                    Gỡ bỏ
                  </button>
                </>
              )}
            </div>
          </div>
        </div>

        {/* H.265 / HEVC Dual Acceleration Architecture (Default Mode 1 + Optional Technician Mode 2) */}
        <div className="pt-3 border-t border-slate-200/70 dark:border-slate-700/80 space-y-2.5">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex items-center gap-2">
              <Zap className="w-4 h-4 text-amber-500" />
              <div>
                <div className="font-bold text-slate-800 dark:text-slate-100">
                  Tăng tốc Giải mã H.265 / HEVC (Không cần mua Microsoft HEVC Store · 100% GPLv3)
                </div>
                <div className="text-[11px] text-slate-500 dark:text-slate-400">
                  Ghi hình 24/7 luôn giữ nguyên H.265 gốc (<code className="font-mono">-c:v copy</code>, tiết kiệm 50% ổ cứng). Chọn chế độ hiển thị phù hợp quy mô công trình:
                </div>
              </div>
            </div>
            <span className="px-2.5 py-1 rounded-full text-[10px] font-bold bg-blue-50 dark:bg-blue-950/60 text-blue-700 dark:text-sky-300 border border-blue-200 dark:border-blue-800">
              Đang bật: {hevcMode === "native_mpv" ? "Hướng 2 · Native mpv (0% CPU)" : "Hướng 1 · FFmpeg Đa-GPU (Mặc định)"}
            </span>
          </div>

          <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
            {/* Direction 1: FFmpeg Multi-GPU (Default) */}
            <div
              className={`p-3.5 rounded-xl border transition flex flex-col justify-between gap-2.5 ${
                hevcMode === "gpu_transcode"
                  ? "bg-blue-50/70 dark:bg-blue-950/35 border-blue-400 dark:border-blue-500/80 ring-1 ring-blue-400/30"
                  : "bg-slate-50 dark:bg-slate-800/60 border-slate-200/80 dark:border-slate-700"
              }`}
            >
              <div className="space-y-1.5">
                <div className="flex items-center justify-between gap-2">
                  <span className="font-bold text-slate-800 dark:text-slate-100 flex items-center gap-1.5">
                    <Zap className="w-3.5 h-3.5 text-blue-500" />
                    Hướng 1: FFmpeg Đa-GPU (Mặc định)
                  </span>
                  <span className="px-2 py-0.5 rounded-full text-[10px] font-bold bg-blue-100 dark:bg-blue-900/60 text-blue-700 dark:text-sky-300">
                    1–16 Camera
                  </span>
                </div>
                <p className="text-[11px] text-slate-600 dark:text-slate-300 leading-relaxed">
                  Tự dùng GPU phần cứng (<b>NVIDIA CUDA · Intel QSV · AMD AMF · Windows DXVA2</b>) chuyển H.265 sang H.264-MSE + âm thanh AAC. Tương thích 100% mọi máy Windows, Web App PWA &amp; Android ngay lập tức.
                </p>
                <div className="flex flex-wrap gap-1 pt-0.5">
                  {(binaries?.gpu_encoders && binaries.gpu_encoders.length > 0
                    ? binaries.gpu_encoders
                    : ["CPU libx264 (Dự phòng)"]
                  ).map((gpu) => (
                    <span
                      key={gpu}
                      className="px-2 py-0.5 rounded-md bg-white/90 dark:bg-slate-900/70 border border-slate-200 dark:border-slate-700 text-[10px] font-mono text-slate-700 dark:text-slate-200"
                    >
                      {gpu}
                    </span>
                  ))}
                </div>
              </div>
              <div className="flex items-center justify-end pt-1">
                {hevcMode === "gpu_transcode" ? (
                  <span className="inline-flex items-center gap-1 px-2.5 py-1 rounded-lg bg-blue-600 text-white font-semibold text-[11px]">
                    <CheckCircle2 className="w-3.5 h-3.5" />
                    Đang kích hoạt (Mặc định)
                  </span>
                ) : (
                  <button
                    onClick={() => handleSwitchHevcMode("gpu_transcode")}
                    className="btn-secondary py-1"
                  >
                    Chuyển về Hướng 1 (Mặc định)
                  </button>
                )}
              </div>
            </div>

            {/* Direction 2: Native GPU Player mpv (Optional for 16-64 H.265 4K cameras) */}
            <div
              className={`p-3.5 rounded-xl border transition flex flex-col justify-between gap-2.5 ${
                hevcMode === "native_mpv"
                  ? "bg-emerald-50/70 dark:bg-emerald-950/35 border-emerald-400 dark:border-emerald-500/80 ring-1 ring-emerald-400/30"
                  : "bg-slate-50 dark:bg-slate-800/60 border-slate-200/80 dark:border-slate-700"
              }`}
            >
              <div className="space-y-1.5">
                <div className="flex items-center justify-between gap-2">
                  <span className="font-bold text-slate-800 dark:text-slate-100 flex items-center gap-1.5">
                    <MonitorPlay className="w-3.5 h-3.5 text-emerald-500" />
                    Hướng 2: Native GPU Player (mpv)
                    {binaries?.mpv_version && (
                      <span className="font-mono text-[10px] text-emerald-600 dark:text-emerald-400">
                        {binaries.mpv_version}
                      </span>
                    )}
                  </span>
                  {renderStatusPill("mpv", !!binaries?.mpv_path, "media")}
                </div>
                <p className="text-[11px] text-slate-600 dark:text-slate-300 leading-relaxed">
                  Dành cho kỹ thuật viên triển khai <b>16–64 camera H.265 4K/8MP</b>: giải mã cứng trực tiếp bằng GPU (<b>D3D11VA / NVDEC / VAAPI</b>) với <b>0% chuyển mã</b>, tự tải &amp; cài miễn phí (GPLv2+/LGPL).
                </p>
                <div className="text-[10px] font-mono text-slate-400 truncate" title={binaries?.mpv_path || ""}>
                  {binaries?.mpv_path || `Chưa cài ${osBin("mpv")} — Bấm tải tự động (~35 MB)`}
                </div>
                {installingMpv && mpvProgress && (
                  <div className="space-y-1 pt-1">
                    <div className="flex justify-between text-[10px] text-emerald-600 dark:text-emerald-300 font-semibold">
                      <span className="truncate">{mpvProgress.message}</span>
                      <span>{mpvProgress.percent}%</span>
                    </div>
                    <div className="w-full h-1.5 rounded-full bg-slate-200 dark:bg-slate-800 overflow-hidden">
                      <div
                        className="h-full bg-emerald-500 transition-all duration-300"
                        style={{ width: `${mpvProgress.percent}%` }}
                      />
                    </div>
                  </div>
                )}
              </div>

              <div className="flex flex-wrap items-center justify-between gap-1.5 pt-1">
                <div className="flex flex-wrap items-center gap-1.5">
                  <button
                    onClick={handleInstallMpv}
                    disabled={installingMpv}
                    className="btn-primary py-1"
                  >
                    <Download className="w-3 h-3" />
                    {installingMpv
                      ? "Đang tải mpv..."
                      : binaries?.mpv_path
                        ? "Cập nhật mpv"
                        : "Tải & Cài mpv tự động"}
                  </button>
                  {binaries?.mpv_path && (
                    <button
                      onClick={async () => {
                        if (hevcMode === "native_mpv") {
                          await onSaveSettings({ ...settings, hevc_mode: "gpu_transcode" });
                        }
                        await handleUninstallMedia("mpv");
                      }}
                      className="btn-danger py-1"
                    >
                      <Trash2 className="w-3 h-3" />
                      Gỡ bỏ
                    </button>
                  )}
                </div>

                {hevcMode === "native_mpv" ? (
                  <span className="inline-flex items-center gap-1 px-2.5 py-1 rounded-lg bg-emerald-600 text-white font-semibold text-[11px]">
                    <CheckCircle2 className="w-3.5 h-3.5" />
                    Đang bật Hướng 2
                  </span>
                ) : (
                  <button
                    onClick={() => handleSwitchHevcMode("native_mpv")}
                    disabled={!binaries?.mpv_path}
                    title={
                      binaries?.mpv_path
                        ? "Bật chế độ Native GPU Player (mpv) trong tab Giám sát"
                        : "Cài đặt mpv trước để bật chế độ này"
                    }
                    className="btn-secondary py-1 disabled:opacity-50"
                  >
                    Bật Hướng 2 (Kỹ thuật)
                  </button>
                )}
              </div>
            </div>
          </div>
        </div>
      </div>

      {/* Section 3: Unified External Protocol Driver Plugins (Merged into 1 Clean Grid) */}
      <div className="glass-card p-4 space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <Plug className="w-4 h-4 text-blue-600" />
            <div>
              <h3 className="font-bold text-slate-800 dark:text-slate-100">
                3. Driver Plugins Giao thức &amp; Cầu nối SDK Hãng ({installedDriverCount}/{unifiedDrivers.length} đã cài · {osArch})
              </h3>
              <p className="text-[11px] text-slate-500 dark:text-slate-400">
                Cài đặt 1 chạm đúng bản cho hệ điều hành hiện tại, tự tách ly tiến trình qua JSON-RPC 2.0. Bấm nhãn trạng thái để kiểm tra hoạt động.
              </p>
            </div>
          </div>
          <div className="flex flex-wrap items-center gap-2">
            <label className="btn-primary cursor-pointer py-1.5">
              <Upload className="w-3.5 h-3.5" />
              Nhập Manifest (.json)
              <input
                type="file"
                accept=".json"
                onChange={handleImportManifest}
                className="hidden"
              />
            </label>
            <button
              onClick={() => api.openDriversFolder().catch(() => {})}
              className="btn-secondary py-1.5"
            >
              <FolderOpen className="w-3.5 h-3.5" />
              Thư mục drivers/
            </button>
            <button
              onClick={() => api.openFolderInExplorer("sdk").catch(() => {})}
              className="btn-secondary py-1.5"
            >
              <FolderOpen className="w-3.5 h-3.5" />
              Thư mục SDK hãng
            </button>
          </div>
        </div>

        {/* Optional remote OS download URL */}
        <div className="flex flex-wrap items-center justify-between gap-2 px-3 py-2 rounded-xl bg-slate-50 dark:bg-slate-800/50 border border-slate-200/70 dark:border-slate-700/80 text-[11px]">
          <span className="text-slate-500 dark:text-slate-400">
            Nguồn tải cầu nối theo OS từ xa (tùy chọn khi dùng bản không kèm file cục bộ):
          </span>
          <input
            type="text"
            value={releaseBaseUrl}
            onChange={(e) => {
              setReleaseBaseUrl(e.target.value);
              localStorage.setItem("cctv_driver_release_url", e.target.value);
            }}
            placeholder="https://github.com/<user>/<repo>/releases/latest/download"
            className="input-base py-1 px-2.5 text-[11px] w-80 max-w-full"
          />
        </div>

        {/* Single Unified Grid of All Protocol Driver Plugins */}
        <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
          {unifiedDrivers.map(({ catalog, installed }) => {
            const isReady = !!installed?.ready;
            const isBusy = installingDriverId === catalog.id;
            const health = healthMap[catalog.id];
            const sdkNote =
              catalog.requiresVendorSdk && isReady && health?.ok
                ? health.sdk_ready
                  ? "SDK hãng: Đã nhận diện trong sdk/"
                  : "Chưa đặt thư viện SDK hãng vào sdk/ (xem tab Tài liệu)"
                : null;

            return (
              <div
                key={catalog.id}
                className="p-3.5 rounded-xl bg-slate-50/90 dark:bg-slate-800/70 border border-slate-200/80 dark:border-slate-700 flex flex-col justify-between gap-2.5"
              >
                <div className="space-y-1">
                  <div className="flex items-start justify-between gap-2">
                    <div className="font-bold text-slate-800 dark:text-slate-100 leading-snug">
                      {catalog.name}
                      {installed?.version && (
                        <span className="ml-1.5 font-mono text-[10px] font-normal text-slate-400">
                          v{installed.version}
                        </span>
                      )}
                    </div>
                    <div className="shrink-0">
                      {renderStatusPill(
                        catalog.id,
                        isReady,
                        "driver",
                        sdkNote || undefined
                      )}
                    </div>
                  </div>
                  <div className="text-[11px] text-slate-500 dark:text-slate-400">
                    {catalog.desc}
                  </div>
                  <div className="text-[10px] text-slate-500 dark:text-slate-400">
                    Hãng: <b>{catalog.brands.join(", ") || "Tùy chỉnh"}</b> ·{" "}
                    <span className="text-emerald-700 dark:text-emerald-400">
                      {catalog.license}
                    </span>
                  </div>
                  {sdkNote && (
                    <div
                      className={`text-[10px] font-medium ${
                        health?.sdk_ready
                          ? "text-emerald-600 dark:text-emerald-400"
                          : "text-amber-600 dark:text-amber-400"
                      }`}
                    >
                      {sdkNote}
                    </div>
                  )}
                  <div
                    className="font-mono text-[10px] text-slate-400 truncate"
                    title={installed?.executable || osBin(catalog.executableStem)}
                  >
                    {installed
                      ? installed.ready
                        ? installed.executable
                        : `Thiếu tệp chạy: ${installed.executable}`
                      : `${osBin(catalog.executableStem)} (${osArch})`}
                  </div>
                </div>

                <div className="flex flex-wrap items-center justify-end gap-1.5 pt-2 border-t border-slate-200/70 dark:border-slate-700/70">
                  {isReady ? (
                    <>
                      <span className="inline-flex items-center gap-1 px-2.5 py-1 rounded-lg bg-emerald-50 dark:bg-emerald-950/50 text-emerald-700 dark:text-emerald-300 border border-emerald-200 dark:border-emerald-800 font-semibold text-[11px]">
                        <CheckCircle2 className="w-3 h-3" />
                        Đã cài đặt
                      </span>
                      <button
                        onClick={() => handleDeleteDriver(catalog.id)}
                        className="btn-danger py-1"
                      >
                        <Trash2 className="w-3 h-3" />
                        Gỡ bỏ
                      </button>
                    </>
                  ) : catalog.isBuiltin ? (
                    <>
                      <button
                        onClick={() => handleInstallDriverPlugin(catalog.id)}
                        disabled={isBusy}
                        className="btn-primary py-1"
                      >
                        <Download className="w-3 h-3" />
                        {isBusy
                          ? "Đang cài..."
                          : installed
                            ? "Cài tệp chạy theo OS"
                            : "Cài đặt Plugin"}
                      </button>
                      {installed && (
                        <button
                          onClick={() => handleDeleteDriver(catalog.id)}
                          className="btn-danger py-1"
                        >
                          <Trash2 className="w-3 h-3" />
                          Xóa
                        </button>
                      )}
                    </>
                  ) : (
                    <button
                      onClick={() => handleDeleteDriver(catalog.id)}
                      className="btn-danger py-1"
                    >
                      <Trash2 className="w-3 h-3" />
                      Gỡ bỏ
                    </button>
                  )}
                </div>
              </div>
            );
          })}
        </div>
      </div>
    </div>
  );
};
