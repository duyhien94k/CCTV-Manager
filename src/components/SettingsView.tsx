import React, { useEffect, useState } from "react";
import {
  CheckCircle2,
  Cpu,
  Database,
  Download,
  ExternalLink,
  Globe,
  Minimize2,
  Power,
  RefreshCw,
  Save,
  Shield,
  Smartphone,
  Upload,
} from "lucide-react";
import { api } from "../api";
import type {
  AppSettings,
  BinaryStatus,
  EditionBuildResult,
  HardwareDiagnostics,
  UpdateInfo,
  WebAppConfig,
  WebAppStatus,
} from "../types";
import { useI18n } from "../utils/i18n";

interface SettingsViewProps {
  settings: AppSettings;
  binaries: BinaryStatus | null;
  onSave: (s: AppSettings) => Promise<void>;
  onRefresh: () => void;
  onNotify: (msg: string) => void;
}

export const SettingsView: React.FC<SettingsViewProps> = ({
  settings,
  binaries,
  onSave,
  onRefresh,
  onNotify,
}) => {
  const { lang, systemLocale, t } = useI18n();
  const [form, setForm] = useState<AppSettings>(settings);
  const [hw, setHw] = useState<HardwareDiagnostics | null>(null);
  const [hwLoading, setHwLoading] = useState(false);
  const [webCfg, setWebCfg] = useState<WebAppConfig>({
    enabled: false,
    port: 8088,
    pin: "",
    viewer_pin: "",
    allow_ptz: true,
  });
  const [webStatus, setWebStatus] = useState<WebAppStatus | null>(null);
  const [dbResult, setDbResult] = useState("");
  const [editionLock, setEditionLock] = useState(true);
  const [editionSeedCams, setEditionSeedCams] = useState(true);
  const [editionZip, setEditionZip] = useState(true);
  const [buildingEdition, setBuildingEdition] = useState<string | null>(null);
  const [lastEditionBuild, setLastEditionBuild] = useState<EditionBuildResult | null>(null);
  const [updateInfo, setUpdateInfo] = useState<UpdateInfo | null>(null);
  const [updateChecking, setUpdateChecking] = useState(false);
  const [updateInstalling, setUpdateInstalling] = useState(false);

  const handleCheckUpdate = async () => {
    setUpdateChecking(true);
    try {
      const info = await api.checkForUpdate();
      setUpdateInfo(info);
      onNotify(
        info.update_available
          ? `Có bản mới v${info.latest_version} (đang dùng v${info.current_version})`
          : `Đang dùng bản mới nhất v${info.current_version}`
      );
    } catch (e) {
      onNotify(String(e));
    } finally {
      setUpdateChecking(false);
    }
  };

  const handleInstallUpdate = async () => {
    if (!updateInfo?.asset_url) return;
    setUpdateInstalling(true);
    onNotify(`Đang tải bản v${updateInfo.latest_version}...`);
    try {
      await api.downloadAndInstallUpdate(updateInfo);
      onNotify("Đã tải xong và mở bộ cài. Cài đè lên bản hiện tại, dữ liệu được giữ nguyên.");
    } catch (e) {
      onNotify(String(e));
    } finally {
      setUpdateInstalling(false);
    }
  };

  const handleBuildEdition = async (ed: "operator" | "manager" | "admin") => {
    setBuildingEdition(ed);
    onNotify(`Đang đóng gói phiên bản ${ed.toUpperCase()} ra Desktop...`);
    try {
      const res = await api.buildEditionPackage(ed, editionLock, editionSeedCams, editionZip);
      setLastEditionBuild(res);
      onNotify(res.message);
    } catch (e) {
      onNotify(`Lỗi tạo gói phiên bản: ${String(e)}`);
    } finally {
      setBuildingEdition(null);
    }
  };

  useEffect(() => {
    setForm(settings);
  }, [settings]);

  const scanHardware = async () => {
    setHwLoading(true);
    try {
      const d = await api.diagnoseHardware();
      setHw(d);
    } catch {
      // ignore
    } finally {
      setHwLoading(false);
    }
  };

  useEffect(() => {
    scanHardware();
    api.getWebappConfig().then(setWebCfg).catch(() => {});
    api.getWebappStatus().then(setWebStatus).catch(() => {});
  }, []);

  const handleToggleWebPwa = async () => {
    const next = { ...webCfg, enabled: !(webStatus?.running ?? false) };
    setWebCfg(next);
    try {
      const st = await api.saveAndApplyWebappConfig(next);
      setWebStatus(st);
      onNotify(
        st.running
          ? st.lan_access
            ? `Đã bật Web Mobile PWA tại ${st.urls[0] || `http://127.0.0.1:${st.port}`}`
            : `Đã bật Web Mobile PWA chỉ trên máy này tại http://127.0.0.1:${st.port}. Đặt mã PIN trong mục MCP/VPN để mở LAN.`
          : "Đã tắt Web Mobile PWA"
      );
    } catch (e) {
      onNotify(String(e));
    }
  };

  const handleApplyShift = async () => {
    const next = { ...form };
    if (form.shift_mode === "day_ai") {
      next.global_ai_enabled = true;
    } else if (form.shift_mode === "night_alarm") {
      next.global_ai_enabled = true;
    } else if (form.shift_mode === "holiday_all") {
      next.global_ai_enabled = true;
    }
    await onSave(next);
    onNotify("Đã áp dụng cấu hình Ca trực vận hành!");
  };

  const handleExportDiagnostics = async () => {
    const [stats, dbOk, backup] = await Promise.all([
      api.getSystemStats().catch(() => null),
      api.dbIntegrityCheck().catch((e) => String(e)),
      api.exportBackupJson().catch(() => "{}"),
    ]);
    const bundle = {
      exported_at: new Date().toISOString(),
      app: "CCTV Manager · Tauri v2",
      hardware: hw,
      system_stats: stats,
      binaries,
      webapp: webStatus,
      sqlite_integrity: dbOk,
      config_snapshot: JSON.parse(backup || "{}"),
    };
    const blob = new Blob([JSON.stringify(bundle, null, 2)], {
      type: "application/json",
    });
    const a = document.createElement("a");
    a.href = URL.createObjectURL(blob);
    a.download = `cctv_manager_diagnostics_${Date.now()}.json`;
    a.click();
    onNotify("Đã xuất gói Chẩn đoán Hệ thống (.json)");
  };

  const handleIntegrity = async () => {
    const res = await api.dbIntegrityCheck().catch((e) => String(e));
    setDbResult(`PRAGMA integrity_check: ${res}`);
    onNotify(`SQLite Integrity Check: ${res}`);
  };

  const handleExportBackup = async () => {
    const json = await api.exportBackupJson();
    const blob = new Blob([json], { type: "application/json" });
    const a = document.createElement("a");
    a.href = URL.createObjectURL(blob);
    a.download = `cctv_manager_backup_${Date.now()}.firecfg.json`;
    a.click();
    onNotify("Đã xuất tệp sao lưu cấu hình .firecfg.json");
  };

  const handleImportBackup = (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (!file) return;
    const reader = new FileReader();
    reader.onload = async () => {
      try {
        const msg = await api.importBackupJson(String(reader.result || ""));
        onRefresh();
        onNotify(msg);
      } catch (err) {
        onNotify(String(err));
      }
    };
    reader.readAsText(file);
  };

  return (
    <div className="h-full flex flex-col gap-3 p-4 overflow-y-auto text-xs">
      {/* Header */}
      <div className="glass-card p-4 flex flex-wrap items-center justify-between gap-2">
        <div>
          <h2 className="text-sm font-bold text-slate-800 dark:text-slate-100">
            {t("settings.title", "Cài đặt Hệ thống & Quản trị Lưu trữ")}
          </h2>
          <p className="text-xs text-slate-500 dark:text-slate-400">
            {t(
              "settings.subtitle",
              "Chẩn đoán phần cứng thật, ngôn ngữ hiển thị, truy cập di động Mobile PWA, Ca trực, tùy biến nhãn OSD trực quan, Cache & Sao lưu .firecfg."
            )}
          </p>
        </div>
        <div className="flex items-center gap-2">
          <button
            onClick={() => {
              scanHardware();
              onRefresh();
              onNotify(
                lang === "en"
                  ? "Refreshed hardware & system diagnostics"
                  : "Đã làm mới toàn bộ thông số phần cứng & hệ thống"
              );
            }}
            className="btn-secondary"
          >
            <RefreshCw className="w-3.5 h-3.5" />
            {t("settings.refresh_all", "Làm mới tất cả")}
          </button>
          <button onClick={() => onSave(form)} className="btn-primary">
            <Save className="w-3.5 h-3.5" />
            {t("settings.save_all", "Lưu tất cả cài đặt")}
          </button>
        </div>
      </div>

      {/* Cập nhật phần mềm */}
      <div className="glass-card p-4 flex flex-wrap items-center justify-between gap-3">
        <div className="min-w-0">
          <h3 className="text-xs font-bold text-slate-800 dark:text-slate-100 flex items-center gap-2">
            <Download className="w-4 h-4 text-blue-500" />
            Cập nhật phần mềm
            {updateInfo && (
              <span className="font-normal text-slate-500 dark:text-slate-400">
                Đang dùng v{updateInfo.current_version}
                {updateInfo.update_available
                  ? ` · Có bản mới v${updateInfo.latest_version}`
                  : " · Mới nhất"}
              </span>
            )}
          </h3>
          {updateInfo?.update_available && updateInfo.release_notes && (
            <p className="mt-1 max-w-2xl whitespace-pre-line text-[11px] leading-relaxed text-slate-500 dark:text-slate-400 line-clamp-4">
              {updateInfo.release_notes}
            </p>
          )}
          {updateInfo?.update_available && !updateInfo.asset_url && (
            <p className="mt-1 text-[11px] text-amber-600 dark:text-amber-400">
              Bản mới chưa có file cài cho hệ điều hành này, hãy tải thủ công từ trang phát hành.
            </p>
          )}
        </div>
        <div className="flex items-center gap-2 shrink-0">
          <button onClick={handleCheckUpdate} disabled={updateChecking} className="btn-secondary">
            <RefreshCw className={`w-3.5 h-3.5 ${updateChecking ? "animate-spin" : ""}`} />
            {updateChecking ? "Đang kiểm tra..." : "Kiểm tra cập nhật"}
          </button>
          {updateInfo?.update_available && updateInfo.asset_url && (
            <button onClick={handleInstallUpdate} disabled={updateInstalling} className="btn-primary">
              <Download className="w-3.5 h-3.5" />
              {updateInstalling
                ? "Đang tải..."
                : `Cập nhật lên v${updateInfo.latest_version}`}
            </button>
          )}
          {updateInfo?.update_available && (
            <a
              href={updateInfo.release_url}
              target="_blank"
              rel="noreferrer"
              className="btn-secondary"
            >
              <ExternalLink className="w-3.5 h-3.5" />
              Trang phát hành
            </a>
          )}
        </div>
      </div>

      {/* Main 2-Column Layout matching original Settings page */}
      <div className="grid grid-cols-1 lg:grid-cols-12 gap-3">
        {/* Left Column */}
        <div className="lg:col-span-6 space-y-3">
          {/* Giao diện, Ngôn ngữ & Hiệu năng thích ứng */}
          <div className="glass-card p-4 space-y-3">
            <div className="flex items-center justify-between gap-2">
              <h3 className="font-bold text-slate-800 dark:text-slate-100">
                {t("settings.appearance_title", "Giao diện, Ngôn ngữ & Hiệu năng thích ứng")}
              </h3>
              <div className="flex p-0.5 rounded-xl bg-slate-100 dark:bg-slate-800 border border-slate-200 dark:border-slate-700 shrink-0">
                {(
                  [
                    ["auto", t("settings.theme_auto", "Tự động")],
                    ["light", t("settings.theme_light", "Sáng")],
                    ["dark", t("settings.theme_dark", "Tối")],
                  ] as const
                ).map(([mode, lbl]) => (
                  <button
                    key={mode}
                    onClick={() => {
                      const next = { ...form, theme: mode };
                      setForm(next);
                      onSave(next);
                    }}
                    className={`px-3 py-1 rounded-lg font-bold transition ${
                      form.theme === mode
                        ? "bg-blue-600 text-white shadow-sm"
                        : "text-slate-500 dark:text-slate-400 hover:text-slate-800 dark:hover:text-slate-200"
                    }`}
                  >
                    {lbl}
                  </button>
                ))}
              </div>
            </div>
            {form.theme === "auto" && (
              <div className="text-[11px] text-blue-600 dark:text-blue-400 font-medium">
                {lang === "en"
                  ? `Syncing with Windows theme (current: ${
                      typeof window !== "undefined" &&
                      window.matchMedia("(prefers-color-scheme: dark)").matches
                        ? "Dark"
                        : "Light"
                    }).`
                  : `Đang tự động đồng bộ theo giao diện Windows (hiện tại: ${
                      typeof window !== "undefined" &&
                      window.matchMedia("(prefers-color-scheme: dark)").matches
                        ? "Tối"
                        : "Sáng"
                    }).`}
              </div>
            )}

            {/* Display Language Selector (Default: Follow System Locale) */}
            <div className="pt-2.5 border-t border-slate-200/70 dark:border-slate-800 space-y-1.5">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <label className="font-semibold text-slate-700 dark:text-slate-200 flex items-center gap-1.5">
                  <Globe className="w-3.5 h-3.5 text-blue-600" />
                  {t("settings.language_label", "Ngôn ngữ hiển thị")}
                </label>
                <div className="flex p-0.5 rounded-xl bg-slate-100 dark:bg-slate-800 border border-slate-200 dark:border-slate-700">
                  {(
                    [
                      ["auto", t("settings.language_auto", "Theo hệ thống")],
                      ["vi", "Tiếng Việt"],
                      ["en", "English"],
                    ] as const
                  ).map(([code, lbl]) => {
                    const active = (form.language || "auto") === code;
                    return (
                      <button
                        key={code}
                        onClick={() => {
                          const next = { ...form, language: code };
                          setForm(next);
                          onSave(next);
                          onNotify(
                            code === "en"
                              ? "Switched interface language to English"
                              : code === "vi"
                              ? "Đã chuyển ngôn ngữ hiển thị sang Tiếng Việt"
                              : `Đã bật ngôn ngữ tự động theo hệ thống (${systemLocale})`
                          );
                        }}
                        className={`px-2.5 py-1 rounded-lg font-bold transition ${
                          active
                            ? "bg-blue-600 text-white shadow-sm"
                            : "text-slate-500 dark:text-slate-400 hover:text-slate-800 dark:hover:text-slate-200"
                        }`}
                      >
                        {lbl}
                      </button>
                    );
                  })}
                </div>
              </div>
              {(form.language || "auto") === "auto" && (
                <div className="text-[11px] text-slate-500 dark:text-slate-400">
                  {t("settings.language_hint_auto", "Đang tự động khớp ngôn ngữ hệ thống")}:{" "}
                  <span className="font-mono font-semibold text-blue-600 dark:text-sky-400">
                    {systemLocale}
                  </span>{" "}
                  → <strong>{lang === "en" ? "English" : "Tiếng Việt"}</strong>
                </div>
              )}
            </div>

            <div className="grid grid-cols-2 gap-3">
              <div>
                <label className="block text-slate-500 mb-1">Chế độ hiệu năng</label>
                <select
                  value={form.performance_mode}
                  onChange={(e) => setForm({ ...form, performance_mode: e.target.value })}
                  className="input-base"
                >
                  <option value="auto">Tự động theo phần cứng</option>
                  <option value="eco">Tiết kiệm CPU / Eco 24/7</option>
                  <option value="balanced">Cân bằng đa kênh</option>
                  <option value="high">Hiệu năng cao (ưu tiên HD)</option>
                </select>
              </div>
              <div>
                <label className="block text-slate-500 mb-1">Đang áp dụng</label>
                <div className="px-3 py-2 rounded-xl bg-emerald-50 dark:bg-emerald-950/50 border border-emerald-200 dark:border-emerald-800 text-emerald-700 dark:text-emerald-300 font-semibold">
                  {form.performance_mode === "eco"
                    ? "Tiết kiệm CPU 24/7"
                    : form.performance_mode === "high"
                    ? "Hiệu năng cao"
                    : "Cân bằng tự động"}
                </div>
              </div>
            </div>
          </div>

          {/* Hành vi Windows, Khay hệ thống & Khởi động */}
          <div className="glass-card p-4 space-y-3">
            <div className="flex items-center justify-between">
              <h3 className="font-bold text-slate-800 dark:text-slate-100 flex items-center gap-1.5">
                <Power className="w-4 h-4 text-blue-600" />
                Hành vi Windows, Khay hệ thống &amp; Khởi động
              </h3>
              <button
                onClick={() => api.hideToTray().catch(() => {})}
                className="btn-secondary py-1"
              >
                <Minimize2 className="w-3 h-3" />
                Ẩn xuống khay ngay
              </button>
            </div>

            <div>
              <label className="block text-slate-500 mb-1">
                Hành động khi bấm nút đóng (dấu X)
              </label>
              <select
                value={form.close_action}
                onChange={(e) => {
                  const next = { ...form, close_action: e.target.value };
                  setForm(next);
                  onSave(next);
                }}
                className="input-base"
              >
                <option value="ask">Luôn hỏi mỗi lần đóng (Thu nhỏ hoặc Tắt hẳn)</option>
                <option value="minimize_tray">Thu nhỏ vào thanh hệ thống (chạy ngầm 24/7)</option>
                <option value="exit">Tắt hẳn ứng dụng ngay lập tức</option>
              </select>
            </div>

            <div className="pt-1 space-y-2.5 border-t border-slate-200/70 dark:border-slate-800">
              <label className="flex items-center justify-between gap-2 cursor-pointer">
                <div>
                  <div className="font-semibold text-slate-800 dark:text-slate-100">
                    Khởi động cùng hệ thống Windows
                  </div>
                  <div className="text-[11px] text-slate-400">
                    Tự động mở CCTV Manager khi đăng nhập Windows (HKCU\...\Run).
                  </div>
                </div>
                <input
                  type="checkbox"
                  checked={form.launch_at_startup}
                  onChange={(e) => {
                    const next = { ...form, launch_at_startup: e.target.checked };
                    setForm(next);
                    onSave(next);
                  }}
                  className="w-4 h-4 accent-blue-600"
                />
              </label>

              <div>
                <label className="block text-slate-500 mb-1">
                  Chế độ hiển thị khi khởi động cùng Windows
                </label>
                <select
                  value={form.start_minimized ? "tray" : "show"}
                  onChange={(e) => {
                    const next = { ...form, start_minimized: e.target.value === "tray" };
                    setForm(next);
                    onSave(next);
                  }}
                  disabled={!form.launch_at_startup}
                  className="input-base disabled:opacity-50"
                >
                  <option value="show">Hiển thị cửa sổ ứng dụng khi khởi động</option>
                  <option value="tray">Chạy ẩn vào thanh hệ thống khi khởi động</option>
                </select>
              </div>
            </div>
          </div>

          {/* Truy cập di động (PWA), Ca trực & Hỗ trợ */}
          <div className="glass-card p-4 space-y-3">
            <div className="flex items-center justify-between">
              <h3 className="font-bold text-slate-800 dark:text-slate-100 flex items-center gap-1.5">
                <Smartphone className="w-4 h-4 text-blue-600" />
                Truy cập di động (PWA), Ca trực &amp; Hỗ trợ
              </h3>
              <span
                className={`px-2.5 py-0.5 rounded-full text-[11px] font-semibold border ${
                  webStatus?.running
                    ? "bg-emerald-50 dark:bg-emerald-950/60 border-emerald-300 text-emerald-700 dark:text-emerald-300"
                    : "glass-pill text-slate-500"
                }`}
              >
                Web PWA: {webStatus?.running ? `Bật :${webStatus.port}` : "Tắt"}
              </span>
            </div>

            <div className="flex flex-wrap items-center gap-2">
              <button onClick={handleToggleWebPwa} className="btn-primary">
                {webStatus?.running
                  ? `Tắt Web Mobile (${webStatus.port})`
                  : `Bật Web Mobile (${webCfg.port})`}
              </button>
              {webStatus?.running && (
                <button
                  onClick={() =>
                    api
                      .openUrlInBrowser(webStatus.urls[0] || `http://127.0.0.1:${webStatus.port}`)
                      .catch(() => {})
                  }
                  className="btn-secondary"
                >
                  <ExternalLink className="w-3.5 h-3.5" />
                  Mở Web App
                </button>
              )}
              <select
                value={form.shift_mode}
                onChange={(e) => setForm({ ...form, shift_mode: e.target.value })}
                className="input-base w-48"
              >
                <option value="day_ai">Ca Ngày (AI Bật · Còi Tắt)</option>
                <option value="night_alarm">Ca Đêm (AI Bật · Còi + Telegram)</option>
                <option value="holiday_all">Ngày Nghỉ (Báo động toàn bộ)</option>
              </select>
              <button onClick={handleApplyShift} className="btn-secondary">
                Áp dụng Ca trực
              </button>
              <button onClick={handleExportDiagnostics} className="btn-secondary">
                <Download className="w-3.5 h-3.5" />
                Xuất gói Chẩn đoán (.json)
              </button>
            </div>
          </div>

          {/* Chẩn đoán phần cứng thật */}
          <div className="glass-card p-4 space-y-2.5">
            <div className="flex items-center justify-between">
              <h3 className="font-bold text-slate-800 dark:text-slate-100 flex items-center gap-1.5">
                <Cpu className="w-4 h-4 text-blue-600" />
                Chẩn đoán phần cứng thật
              </h3>
              <button onClick={scanHardware} disabled={hwLoading} className="btn-secondary py-1">
                <RefreshCw className={`w-3 h-3 ${hwLoading ? "animate-spin" : ""}`} />
                Quét phần cứng
              </button>
            </div>

            <div className="space-y-1.5 text-slate-600 dark:text-slate-300">
              <div className="flex justify-between gap-2">
                <span className="text-slate-400">CPU:</span>
                <span className="font-semibold text-right">
                  {hw ? `${hw.cpu_brand} (${hw.cpu_cores} luồng)` : "Đang đọc..."}
                </span>
              </div>
              <div className="flex justify-between gap-2">
                <span className="text-slate-400">RAM:</span>
                <span className="font-semibold">
                  {hw ? `${hw.ram_used_gb.toFixed(1)} / ${hw.ram_total_gb.toFixed(1)} GB` : "Đang đọc..."}
                </span>
              </div>
              <div className="flex justify-between gap-2">
                <span className="text-slate-400">GPU (WMI):</span>
                <span className="font-semibold text-right">
                  {hw ? hw.gpus.join(" + ") : "Đang đọc Win32_VideoController..."}
                </span>
              </div>
              <div className="flex justify-between gap-2">
                <span className="text-slate-400">Giải mã phần cứng:</span>
                <span className="text-emerald-600 dark:text-emerald-400 font-semibold text-right">
                  {hw ? hw.webview_hw_decode : "Đang kiểm tra..."}
                </span>
              </div>
              <div className="pt-2 border-t border-slate-200/70 dark:border-slate-800 space-y-1 text-[11px]">
                <div className="flex items-center gap-1.5">
                  <CheckCircle2
                    className={`w-3.5 h-3.5 ${binaries?.go2rtc_path ? "text-emerald-500" : "text-amber-500"}`}
                  />
                  <span className="truncate">
                    go2rtc: {binaries?.go2rtc_path || "Chưa tìm thấy"} (:{binaries?.go2rtc_port})
                  </span>
                </div>
                <div className="flex items-center gap-1.5">
                  <CheckCircle2
                    className={`w-3.5 h-3.5 ${binaries?.ffmpeg_path ? "text-emerald-500" : "text-amber-500"}`}
                  />
                  <span className="truncate">ffmpeg: {binaries?.ffmpeg_path || "Chưa tìm thấy"}</span>
                </div>
              </div>
            </div>
          </div>
        </div>

        {/* Right Column */}
        <div className="lg:col-span-6 space-y-3">
          {/* Tên camera trên video (OSD) + Live Preview */}
          <div className="glass-card p-4 space-y-3">
            <div className="flex items-center justify-between">
              <h3 className="font-bold text-slate-800 dark:text-slate-100">
                Tên camera trên video (OSD)
              </h3>
              <button onClick={() => onSave(form)} className="btn-primary py-1.5">
                Lưu OSD
              </button>
            </div>

            <div className="flex flex-wrap gap-4">
              <label className="flex items-center gap-1.5">
                <input
                  type="checkbox"
                  checked={form.osd_show_name}
                  onChange={(e) => setForm({ ...form, osd_show_name: e.target.checked })}
                  className="accent-blue-600"
                />
                Hiện tên camera
              </label>
              <label className="flex items-center gap-1.5">
                <input
                  type="checkbox"
                  checked={form.osd_show_fullscreen}
                  onChange={(e) => setForm({ ...form, osd_show_fullscreen: e.target.checked })}
                  className="accent-blue-600"
                />
                Hiện tên khi fullscreen
              </label>
              <label className="flex items-center gap-1.5">
                <input
                  type="checkbox"
                  checked={form.osd_show_time}
                  onChange={(e) => setForm({ ...form, osd_show_time: e.target.checked })}
                  className="accent-blue-600"
                />
                Hiện đồng hồ OSD
              </label>
            </div>

            <div className="grid grid-cols-2 gap-4">
              <div>
                <div className="font-semibold mb-1">Cỡ chữ ({form.osd_font_size} px)</div>
                <input
                  type="range"
                  min={10}
                  max={22}
                  value={form.osd_font_size}
                  onChange={(e) => setForm({ ...form, osd_font_size: Number(e.target.value) })}
                  className="w-full accent-blue-600"
                />
              </div>
              <div>
                <div className="font-semibold mb-1">Độ đậm nền ({form.osd_bg_opacity}%)</div>
                <input
                  type="range"
                  min={0}
                  max={100}
                  value={form.osd_bg_opacity}
                  onChange={(e) => setForm({ ...form, osd_bg_opacity: Number(e.target.value) })}
                  className="w-full accent-blue-600"
                />
              </div>
            </div>

            {/* Live OSD Preview Box */}
            <div className="h-24 rounded-xl bg-slate-900 p-3 flex items-start">
              {form.osd_show_name && (
                <div
                  style={{
                    fontSize: `${form.osd_font_size}px`,
                    backgroundColor: `rgba(0, 0, 0, ${form.osd_bg_opacity / 100})`,
                  }}
                  className="px-3 py-1 rounded-full text-white font-semibold border border-white/10"
                >
                  CAM-01 · Cổng chính {form.osd_show_time ? "· 16:05:00" : ""}
                </div>
              )}
            </div>
          </div>

          {/* Cache và dung lượng */}
          <div className="glass-card p-4 space-y-3">
            <h3 className="font-bold text-slate-800 dark:text-slate-100">Cache và dung lượng</h3>
            <div className="grid grid-cols-2 gap-3">
              <div>
                <label className="block text-slate-500 mb-1">Buffer RAM (MB)</label>
                <input
                  type="number"
                  value={form.ram_buffer_mb}
                  onChange={(e) =>
                    setForm({ ...form, ram_buffer_mb: Number(e.target.value) || 256 })
                  }
                  className="input-base"
                />
              </div>
              <div>
                <label className="block text-slate-500 mb-1">Cache ổ C (MB)</label>
                <input
                  type="number"
                  value={form.cache_c_mb}
                  onChange={(e) =>
                    setForm({ ...form, cache_c_mb: Number(e.target.value) || 1024 })
                  }
                  className="input-base"
                />
              </div>
              <div>
                <label className="block text-slate-500 mb-1">Giữ media lỗi (giờ)</label>
                <input
                  type="number"
                  value={form.keep_error_media_hours}
                  onChange={(e) =>
                    setForm({ ...form, keep_error_media_hours: Number(e.target.value) || 24 })
                  }
                  className="input-base"
                />
              </div>
              <div>
                <label className="block text-slate-500 mb-1">Video trước sự kiện (giây)</label>
                <input
                  type="number"
                  value={form.pre_record_sec}
                  onChange={(e) =>
                    setForm({ ...form, pre_record_sec: Number(e.target.value) || 10 })
                  }
                  className="input-base"
                />
              </div>
            </div>
          </div>

          {/* Đường dẫn nhị phân & Sao lưu chuyển máy */}
          <div className="glass-card p-4 space-y-3">
            <h3 className="font-bold text-slate-800 dark:text-slate-100 flex items-center gap-1.5">
              <Shield className="w-4 h-4 text-blue-600" />
              Chỉ mục SQLite, Sao lưu (.firecfg) &amp; Đường dẫn nhị phân
            </h3>
            <div className="grid grid-cols-2 gap-3">
              <div>
                <label className="block text-slate-500 mb-1">ffmpeg.exe tùy chỉnh</label>
                <input
                  value={form.custom_ffmpeg_path}
                  onChange={(e) => setForm({ ...form, custom_ffmpeg_path: e.target.value })}
                  placeholder="Để trống để tự tìm"
                  className="input-base font-mono"
                />
              </div>
              <div>
                <label className="block text-slate-500 mb-1">go2rtc.exe tùy chỉnh</label>
                <input
                  value={form.custom_go2rtc_path}
                  onChange={(e) => setForm({ ...form, custom_go2rtc_path: e.target.value })}
                  placeholder="Để trống để tự tìm"
                  className="input-base font-mono"
                />
              </div>
            </div>

            <div className="flex flex-wrap gap-2 pt-1">
              <button onClick={handleExportBackup} className="btn-secondary">
                <Download className="w-3.5 h-3.5" />
                Xuất cấu hình (.firecfg)
              </button>
              <label className="btn-secondary cursor-pointer">
                <Upload className="w-3.5 h-3.5" />
                Nhập cấu hình (.firecfg)
                <input
                  type="file"
                  accept=".json,.firecfg"
                  onChange={handleImportBackup}
                  className="hidden"
                />
              </label>
              <button onClick={handleIntegrity} className="btn-secondary">
                <Database className="w-3.5 h-3.5" />
                Kiểm tra SQLite
              </button>
            </div>
            {dbResult && <div className="text-emerald-600 font-semibold">{dbResult}</div>}
          </div>

          {/* 1-Click Edition Package Builder (Operator / Manager / Administrator) */}
          <div className="glass-card p-4 space-y-3 border-blue-200/80 dark:border-blue-900/60">
            <div>
              <h3 className="font-bold text-slate-800 dark:text-slate-100 flex items-center gap-1.5">
                <Shield className="w-4 h-4 text-blue-600" />
                Tự tạo Phiên bản Đóng gói (Operator · Manager · Administrator)
              </h3>
              <p className="text-[11px] text-slate-500 dark:text-slate-400 mt-0.5">
                Tự động đóng gói ra Desktop bản chạy gọn nhẹ đúng theo từng cấp quyền (tự lược bỏ các tab, nút và công cụ ngoài quyền hạn).
              </p>
            </div>

            <div className="flex flex-wrap gap-4 text-[11px]">
              <label className="flex items-center gap-1.5 cursor-pointer">
                <input
                  type="checkbox"
                  checked={editionLock}
                  onChange={(e) => setEditionLock(e.target.checked)}
                  className="accent-blue-600"
                />
                Khóa cứng quyền hạn (không cho tự nâng lên Admin)
              </label>
              <label className="flex items-center gap-1.5 cursor-pointer">
                <input
                  type="checkbox"
                  checked={editionSeedCams}
                  onChange={(e) => setEditionSeedCams(e.target.checked)}
                  className="accent-blue-600"
                />
                Kèm sẵn danh sách camera hiện tại (chạy ngay không cần cài lại)
              </label>
              <label className="flex items-center gap-1.5 cursor-pointer">
                <input
                  type="checkbox"
                  checked={editionZip}
                  onChange={(e) => setEditionZip(e.target.checked)}
                  className="accent-blue-600"
                />
                Nén kèm tệp .zip tiện gửi đi
              </label>
            </div>

            <div className="grid grid-cols-1 sm:grid-cols-3 gap-2">
              <button
                onClick={() => handleBuildEdition("operator")}
                disabled={!!buildingEdition}
                className="p-2.5 rounded-xl border border-amber-300 dark:border-amber-800 bg-amber-50/70 dark:bg-amber-950/40 hover:bg-amber-100/80 text-left transition disabled:opacity-50"
              >
                <div className="font-bold text-amber-800 dark:text-amber-300 text-xs">
                  {buildingEdition === "operator" ? "Đang tạo..." : "Tạo bản Operator"}
                </div>
                <div className="text-[10px] text-slate-600 dark:text-slate-400 mt-0.5">
                  Chỉ xem trực tiếp · Không kèm FFmpeg/SDK · Siêu nhẹ (~60 MB)
                </div>
              </button>

              <button
                onClick={() => handleBuildEdition("manager")}
                disabled={!!buildingEdition}
                className="p-2.5 rounded-xl border border-blue-300 dark:border-blue-800 bg-blue-50/70 dark:bg-blue-950/40 hover:bg-blue-100/80 text-left transition disabled:opacity-50"
              >
                <div className="font-bold text-blue-800 dark:text-blue-300 text-xs">
                  {buildingEdition === "manager" ? "Đang tạo..." : "Tạo bản Manager"}
                </div>
                <div className="text-[10px] text-slate-600 dark:text-slate-400 mt-0.5">
                  Xem trực tiếp, PTZ, Đàm thoại, Xem lại SD/PC, E-Map &amp; Báo cáo
                </div>
              </button>

              <button
                onClick={() => handleBuildEdition("admin")}
                disabled={!!buildingEdition}
                className="p-2.5 rounded-xl border border-emerald-300 dark:border-emerald-800 bg-emerald-50/70 dark:bg-emerald-950/40 hover:bg-emerald-100/80 text-left transition disabled:opacity-50"
              >
                <div className="font-bold text-emerald-800 dark:text-emerald-300 text-xs">
                  {buildingEdition === "admin" ? "Đang tạo..." : "Tạo bản Administrator"}
                </div>
                <div className="text-[10px] text-slate-600 dark:text-slate-400 mt-0.5">
                  Đầy đủ 100% tính năng quản trị, AI, Cloud, Plugin &amp; Cài đặt
                </div>
              </button>
            </div>

            {lastEditionBuild && (
              <div className="p-2.5 rounded-xl bg-emerald-50 dark:bg-emerald-950/50 border border-emerald-200 dark:border-emerald-800 text-[11px] text-emerald-800 dark:text-emerald-200">
                <div className="font-bold">{lastEditionBuild.message}</div>
                <div className="font-mono text-[10px] opacity-85 truncate mt-0.5">
                  Thư mục: {lastEditionBuild.output_dir}
                  {lastEditionBuild.zip_path ? ` · ZIP: ${lastEditionBuild.zip_path}` : ""}
                </div>
              </div>
            )}
          </div>
        </div>
      </div>
    </div>
  );
};
