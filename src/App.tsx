import React, { Suspense, lazy, useCallback, useEffect, useRef, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { listen } from "@tauri-apps/api/event";
import { api, isTauri } from "./api";
import { TopBar } from "./components/TopBar";
import { Sidebar } from "./components/Sidebar";
import { HomeView } from "./components/HomeView";

// Code-split every non-home screen so the initial bundle only carries the
// shell + Home; each view loads on first visit to its tab.
const LiveView = lazy(() =>
  import("./components/LiveView").then((m) => ({ default: m.LiveView }))
);
const PlaybackView = lazy(() =>
  import("./components/PlaybackView").then((m) => ({ default: m.PlaybackView }))
);
const CamerasView = lazy(() =>
  import("./components/CamerasView").then((m) => ({ default: m.CamerasView }))
);
const RecordingView = lazy(() =>
  import("./components/RecordingView").then((m) => ({ default: m.RecordingView }))
);
const AiSecurityView = lazy(() =>
  import("./components/AiSecurityView").then((m) => ({ default: m.AiSecurityView }))
);
const AlertsView = lazy(() =>
  import("./components/AlertsView").then((m) => ({ default: m.AlertsView }))
);
const McpVpnView = lazy(() =>
  import("./components/McpVpnView").then((m) => ({ default: m.McpVpnView }))
);
const EMapView = lazy(() =>
  import("./components/EMapView").then((m) => ({ default: m.EMapView }))
);
const ReportsView = lazy(() =>
  import("./components/ReportsView").then((m) => ({ default: m.ReportsView }))
);
const PluginsView = lazy(() =>
  import("./components/PluginsView").then((m) => ({ default: m.PluginsView }))
);
const DocsView = lazy(() =>
  import("./components/DocsAndHelpViews").then((m) => ({ default: m.DocsView }))
);
const SettingsView = lazy(() =>
  import("./components/SettingsView").then((m) => ({ default: m.SettingsView }))
);
const SpotMonitorView = lazy(() =>
  import("./components/SpotMonitorView").then((m) => ({ default: m.SpotMonitorView }))
);

const ViewFallback = () => (
  <div className="flex h-full items-center justify-center text-sm text-slate-500 dark:text-slate-400">
    Đang tải màn hình…
  </div>
);
import { BroadcastModal, CloseConfirmModal, RoleModal } from "./components/Modals";
import { triggerLocalAlarm } from "./utils/localAlarm";
import { getRoleCapabilities, normalizeRole, type UserRole } from "./utils/permissions";
import { I18nProvider, resolveLanguage } from "./utils/i18n";
import type {
  AppSettings,
  BinaryStatus,
  Camera,
  DiscoveredDevice,
  GridLayoutId,
  NvrDevice,
  SecurityEvent,
  SystemStats,
  TabId,
} from "./types";

const DEFAULT_SETTINGS: AppSettings = {
  theme: "auto",
  eco_mode: false,
  global_ai_enabled: true,
  admin_pin: "",
  admin_pin_set: false,
  custom_ffmpeg_path: "",
  custom_go2rtc_path: "",
  osd_show_name: true,
  osd_show_time: true,
  osd_show_status: true,
  osd_show_fullscreen: true,
  osd_font_size: 13,
  osd_bg_opacity: 65,
  performance_mode: "auto",
  shift_mode: "day_ai",
  auto_lock_minutes: 0,
  ram_buffer_mb: 256,
  cache_c_mb: 1024,
  keep_error_media_hours: 24,
  pre_record_sec: 10,
  close_action: "ask",
  launch_at_startup: false,
  start_minimized: false,
  hevc_mode: "gpu_transcode",
  language: "auto",
  users: [],
};

export default function App() {
  // Independent 2nd-screen Spot Monitor window mode (?spot=1)
  if (
    typeof window !== "undefined" &&
    new URLSearchParams(window.location.search).get("spot") === "1"
  ) {
    return (
      <Suspense fallback={<ViewFallback />}>
        <SpotMonitorView />
      </Suspense>
    );
  }

  const [activeTab, setActiveTab] = useState<TabId>("home");
  const [playbackFocusCamId, setPlaybackFocusCamId] = useState<string | undefined>(undefined);
  const [layout, setLayout] = useState<GridLayoutId>("4");
  const layoutTouchedRef = useRef<boolean>(false);
  const pickBestLayoutForCount = (count: number): GridLayoutId =>
    count <= 1
      ? "1"
      : count <= 4
      ? "4"
      : count <= 6
      ? "1+5"
      : count <= 8
      ? "1+7"
      : count <= 9
      ? "9"
      : count <= 13
      ? "1+12"
      : count <= 16
      ? "16"
      : count <= 25
      ? "25"
      : count <= 35
      ? "35"
      : "64";
  const handleUserChangeLayout = (l: GridLayoutId) => {
    layoutTouchedRef.current = true;
    setLayout(l);
  };
  const [autoTour, setAutoTour] = useState(false);
  const [tourInterval, setTourInterval] = useState(15);
  const [sidebarCollapsed, setSidebarCollapsed] = useState(false);
  const [isFullscreen, setIsFullscreen] = useState(false);
  const [activeRole, setActiveRole] = useState<UserRole>("admin");
  const [editionLocked, setEditionLocked] = useState(false);
  const [currentUser, setCurrentUser] = useState("admin");
  const roleCaps = getRoleCapabilities(activeRole);
  const roleLocked = activeRole !== "admin";

  const [settings, setSettings] = useState<AppSettings>(DEFAULT_SETTINGS);
  const [stats, setStats] = useState<SystemStats | null>(null);
  const [binaries, setBinaries] = useState<BinaryStatus | null>(null);
  const [cameras, setCameras] = useState<Camera[]>([]);
  const [nvrs, setNvrs] = useState<NvrDevice[]>([]);
  const [discovered, setDiscovered] = useState<DiscoveredDevice[]>([]);
  const [scanning, setScanning] = useState(false);
  const [unreadAlerts, setUnreadAlerts] = useState(0);

  const [showBroadcast, setShowBroadcast] = useState(false);
  const [showRoleModal, setShowRoleModal] = useState(false);
  const [showCloseModal, setShowCloseModal] = useState(false);
  const [toast, setToast] = useState<string | null>(null);

  const notify = useCallback((msg: string) => {
    setToast(msg);
  }, []);

  useEffect(() => {
    if (!toast) return;
    const t = setTimeout(() => setToast(null), 6000);
    return () => clearTimeout(t);
  }, [toast]);

  // Tự kiểm tra bản cập nhật một lần khi mở app (im lặng nếu lỗi/không có bản mới)
  useEffect(() => {
    if (!isTauri()) return;
    const t = setTimeout(() => {
      api
        .checkForUpdate()
        .then((info) => {
          if (info.update_available) {
            notify(
              `Có bản cập nhật v${info.latest_version} (đang dùng v${info.current_version}). Vào Cài đặt > Cập nhật phần mềm để nâng cấp.`
            );
          }
        })
        .catch(() => {});
    }, 4000);
    return () => clearTimeout(t);
  }, [notify]);

  // Apply auto / light / dark theme to <html> with live OS theme listener
  useEffect(() => {
    const root = document.documentElement;
    const mq = window.matchMedia("(prefers-color-scheme: dark)");
    const apply = () => {
      const isDark =
        settings.theme === "dark" || (settings.theme === "auto" && mq.matches);
      if (isDark) root.classList.add("dark");
      else root.classList.remove("dark");
    };
    apply();
    mq.addEventListener("change", apply);
    return () => mq.removeEventListener("change", apply);
  }, [settings.theme]);

  // Sync .eco-mode class on <html> to disable expensive GPU backdrop blurs in 24/7 Eco Mode
  useEffect(() => {
    const root = document.documentElement;
    if (settings.eco_mode) root.classList.add("eco-mode");
    else root.classList.remove("eco-mode");
  }, [settings.eco_mode]);

  const refreshAll = useCallback(async () => {
    try {
      const [st, bins, cams, nvrList, cfg, evs] = await Promise.all([
        api.getSystemStats(),
        api.getBinaryStatus(),
        api.listCameras(),
        api.listNvrs(),
        api.getAppSettings(),
        api.listEvents(),
      ]);
      setStats(st);
      setBinaries(bins);
      setCameras(cams);
      setNvrs(nvrList);
      setSettings({ ...DEFAULT_SETTINGS, ...cfg });
      setUnreadAlerts(evs.filter((e) => !e.acknowledged).length);
    } catch {
      // ignore if outside Tauri preview
    }
  }, []);

  useEffect(() => {
    refreshAll();
    api
      .getEditionProfile()
      .then((ed) => {
        const r = normalizeRole(ed.edition);
        setActiveRole(r);
        setEditionLocked(!!ed.locked);
        setCurrentUser(r);
        const caps = getRoleCapabilities(r);
        if (!caps.allowedTabs.includes("home")) {
          setActiveTab(caps.allowedTabs[0] || "live");
        }
      })
      .catch(() => {});
  }, [refreshAll]);

  // Whenever role changes, force activeTab onto an allowed tab so restricted tabs unmount completely
  useEffect(() => {
    if (!roleCaps.allowedTabs.includes(activeTab)) {
      setActiveTab(roleCaps.allowedTabs[0] || "live");
    }
  }, [activeRole, activeTab, roleCaps.allowedTabs]);

  // Adaptive system stats polling: 10s in 24/7 Eco Mode, 3s normal, and paused when window is hidden
  useEffect(() => {
    const intervalMs = settings.eco_mode ? 10000 : 3000;
    const poll = () => {
      if (document.hidden) return;
      api.getSystemStats().then(setStats).catch(() => {});
    };
    const iv = setInterval(poll, intervalMs);
    const onVis = () => {
      if (!document.hidden) poll();
    };
    document.addEventListener("visibilitychange", onVis);
    return () => {
      clearInterval(iv);
      document.removeEventListener("visibilitychange", onVis);
    };
  }, [settings.eco_mode]);

  // Listen for native window Close (X) request when close_action === "ask"
  useEffect(() => {
    if (!isTauri()) return;
    let unlisten: (() => void) | null = null;
    listen("app-close-requested", () => {
      setShowCloseModal(true);
    }).then((fn) => {
      unlisten = fn;
    });
    return () => {
      if (unlisten) unlisten();
    };
  }, []);

  // Idle auto-lock to Operator if configured in RBAC
  useEffect(() => {
    if (roleLocked || !settings.auto_lock_minutes || settings.auto_lock_minutes <= 0) return;
    let timer: ReturnType<typeof setTimeout>;
    const reset = () => {
      clearTimeout(timer);
      timer = setTimeout(() => {
        setActiveRole("operator");
        setCurrentUser("operator");
        notify(`Tự động khóa về chế độ Operator sau ${settings.auto_lock_minutes} phút không thao tác`);
      }, settings.auto_lock_minutes * 60 * 1000);
    };
    reset();
    window.addEventListener("mousemove", reset);
    window.addEventListener("keydown", reset);
    return () => {
      clearTimeout(timer);
      window.removeEventListener("mousemove", reset);
      window.removeEventListener("keydown", reset);
    };
  }, [roleLocked, settings.auto_lock_minutes, notify]);

  // Listen for live security events from Rust to trigger LocalAlarm (siren / Vietnamese TTS / Spot Monitor)
  useEffect(() => {
    if (!isTauri()) return;
    let unlisten: (() => void) | null = null;
    listen<SecurityEvent>("security-event-triggered", async (ev) => {
      try {
        const alertCfg = await api.getAlertConfig();
        await triggerLocalAlarm(ev.payload, alertCfg, stats?.go2rtc_port);
      } catch {}
    }).then((u) => {
      unlisten = u;
    });
    return () => {
      if (unlisten) unlisten();
    };
  }, [stats?.go2rtc_port]);

  const handleScanLan = async (bindIp?: string) => {
    setActiveTab("cameras");
    setScanning(true);
    notify("Đang quét thiết bị ONVIF / SADP / DHIP trên mạng LAN...");
    try {
      const found = await api.scanLanOnvif(bindIp);
      setDiscovered(found);
      notify(`Quét LAN hoàn tất: tìm thấy ${found.length} thiết bị camera`);
    } catch (e) {
      notify(`Lỗi quét LAN: ${e}`);
    } finally {
      setScanning(false);
    }
  };

  const handleSaveSettings = async (next: AppSettings) => {
    setSettings(next);
    await api.saveAppSettings(next).catch(() => {});
    refreshAll();
    notify("Đã lưu cấu hình hệ thống");
  };

  const handleToggleFullscreen = async () => {
    try {
      if (isTauri()) {
        const win = getCurrentWindow();
        const cur = await win.isFullscreen();
        await win.setFullscreen(!cur);
        setIsFullscreen(!cur);
      } else {
        if (!document.fullscreenElement) {
          await document.documentElement.requestFullscreen();
          setIsFullscreen(true);
        } else {
          await document.exitFullscreen();
          setIsFullscreen(false);
        }
      }
    } catch {
      // ignore
    }
  };

  const resolvedLang = resolveLanguage(settings.language);

  return (
    <I18nProvider language={settings.language}>
    <div className="h-screen w-screen flex flex-col app-bg text-slate-800 dark:text-slate-100 overflow-hidden">
      <TopBar
        activeTab={activeTab}
        layout={layout}
        onChangeLayout={handleUserChangeLayout}
        autoTour={autoTour}
        onToggleAutoTour={() => setAutoTour((v) => !v)}
        tourInterval={tourInterval}
        onChangeTourInterval={setTourInterval}
        ecoMode={settings.eco_mode}
        onToggleEcoMode={() =>
          handleSaveSettings({ ...settings, eco_mode: !settings.eco_mode })
        }
        stats={stats}
        unreadAlerts={unreadAlerts}
        roleCaps={roleCaps}
        editionLocked={editionLocked}
        theme={settings.theme}
        isFullscreen={isFullscreen}
        sidebarCollapsed={sidebarCollapsed}
        onToggleSidebar={() => setSidebarCollapsed((v) => !v)}
        onToggleTheme={() => {
          const order = ["auto", "light", "dark"] as const;
          const idx = order.indexOf(settings.theme as "auto" | "light" | "dark");
          const nextTheme = order[(idx + 1) % order.length];
          handleSaveSettings({ ...settings, theme: nextTheme });
          notify(
            nextTheme === "auto"
              ? "Đã chuyển giao diện: Tự động theo Windows"
              : nextTheme === "light"
              ? "Đã chuyển giao diện: Sáng (Light Glassmorphism)"
              : "Đã chuyển giao diện: Tối (Dark Glassmorphism)"
          );
        }}
        onOpenWebApp={async () => {
          try {
            const st = await api.getWebappStatus();
            if (!st.running) {
              const cfg = await api.getWebappConfig();
              const started = await api.saveAndApplyWebappConfig({ ...cfg, enabled: true });
              const u = started.urls[0] || `http://127.0.0.1:${started.port}`;
              await api.openUrlInBrowser(u);
              notify(
                started.lan_access
                  ? `Đã bật và mở Web App tại ${u}`
                  : `Đã mở Web App chỉ trên máy này tại ${u}. Đặt mã PIN để mở truy cập LAN.`
              );
            } else {
              const u = st.urls[0] || `http://127.0.0.1:${st.port}`;
              await api.openUrlInBrowser(u);
              notify(`Đang mở Web App tại ${u}`);
            }
          } catch (e) {
            notify(`Lỗi mở Web App: ${e}`);
          }
        }}
        onOpenBroadcast={() => setShowBroadcast(true)}
        onOpenRoleModal={() => setShowRoleModal(true)}
        onOpenSettings={() => {
          if (!roleCaps.canSettings) {
            notify("Chỉ tài khoản Administrator mới có quyền mở Cài đặt hệ thống.");
            setShowRoleModal(true);
          } else {
            setActiveTab("settings");
          }
        }}
        onToggleFullscreen={handleToggleFullscreen}
        onGoAlerts={() => roleCaps.canAlerts && setActiveTab("alerts")}
      />

      <div className="flex-1 flex min-h-0 overflow-hidden">
        <Sidebar
          activeTab={activeTab}
          allowedTabs={roleCaps.allowedTabs}
          onSelect={(t) => {
            if (!roleCaps.allowedTabs.includes(t)) return;
            if (t === "live" && !layoutTouchedRef.current) {
              setLayout(pickBestLayoutForCount(cameras.length));
            }
            setActiveTab(t);
          }}
        />

        <main className="flex-1 min-w-0 min-h-0 overflow-hidden">
          <Suspense fallback={<ViewFallback />}>
          {activeTab === "home" && roleCaps.allowedTabs.includes("home") && (
            <HomeView
              stats={stats}
              cameras={cameras}
              nvrs={nvrs}
              roleCaps={roleCaps}
              aiEnabled={settings.global_ai_enabled}
              onNavigate={(t) => {
                if (roleCaps.allowedTabs.includes(t)) setActiveTab(t);
                else notify(`Quyền ${roleCaps.shortLabel} không bao gồm mục này.`);
              }}
              onOpenLive35={(l) => {
                if (l) {
                  layoutTouchedRef.current = true;
                  setLayout(l);
                } else if (!layoutTouchedRef.current) {
                  setLayout(pickBestLayoutForCount(cameras.length));
                }
                setActiveTab("live");
              }}
              onRefresh={refreshAll}
              onNotify={notify}
              onOpenBroadcast={() => roleCaps.canBroadcast && setShowBroadcast(true)}
              onOpenRoleModal={() => setShowRoleModal(true)}
              onOpenSettings={() => roleCaps.canSettings && setActiveTab("settings")}
              onQuickScanLan={() => roleCaps.canManageDevices && handleScanLan()}
            />
          )}

          {activeTab === "live" && (
            <LiveView
              cameras={cameras}
              stats={stats}
              layout={layout}
              onChangeLayout={handleUserChangeLayout}
              ecoMode={settings.eco_mode}
              autoTour={autoTour}
              tourInterval={tourInterval}
              settings={settings}
              roleCaps={roleCaps}
              sidebarCollapsed={sidebarCollapsed}
              onScanLan={handleScanLan}
              onAddCamera={() => setActiveTab("cameras")}
              onOpenPlayback={(cam) => {
                setPlaybackFocusCamId(cam.id);
                setActiveTab("playback");
              }}
              onRefresh={refreshAll}
              onNotify={notify}
            />
          )}

          {activeTab === "playback" && (
            <PlaybackView
              cameras={cameras}
              initialCameraId={playbackFocusCamId}
              onNotify={notify}
            />
          )}

          {activeTab === "cameras" && (
            <CamerasView
              cameras={cameras}
              nvrs={nvrs}
              discovered={discovered}
              scanning={scanning}
              onScanLan={handleScanLan}
              onRefresh={refreshAll}
              onNotify={notify}
            />
          )}

          {activeTab === "recording" && (
            <RecordingView
              cameras={cameras}
              stats={stats}
              onRefresh={refreshAll}
              onNotify={notify}
            />
          )}

          {activeTab === "ai" && (
            <AiSecurityView
              cameras={cameras}
              globalAiEnabled={settings.global_ai_enabled}
              onToggleGlobalAi={(v) =>
                handleSaveSettings({ ...settings, global_ai_enabled: v })
              }
              onRefresh={refreshAll}
              onNotify={notify}
            />
          )}

          {activeTab === "alerts" && (
            <AlertsView cameras={cameras} onNotify={notify} />
          )}

          {activeTab === "mcp_vpn" && (
            <McpVpnView
              binaries={binaries}
              onRefresh={refreshAll}
              onNotify={notify}
            />
          )}

          {activeTab === "emap" && (
            <EMapView cameras={cameras} nvrs={nvrs} onNotify={notify} />
          )}

          {activeTab === "reports" && (
            <ReportsView cameras={cameras} onNotify={notify} />
          )}

          {activeTab === "plugins" && (
            <PluginsView
              binaries={binaries}
              settings={settings}
              onSaveSettings={handleSaveSettings}
              onRefresh={refreshAll}
              onNotify={notify}
            />
          )}

          {activeTab === "docs" && <DocsView />}
          {activeTab === "settings" && (
            <SettingsView
              settings={settings}
              binaries={binaries}
              onSave={handleSaveSettings}
              onRefresh={refreshAll}
              onNotify={notify}
            />
          )}
          </Suspense>
        </main>
      </div>

      {/* Bottom Status Footer Bar */}
      <footer className="h-7 px-4 bg-white/85 dark:bg-[#0c1425]/95 border-t border-[#dce6f5] dark:border-[#1c2d4e] flex items-center justify-between text-[11px] text-slate-500 dark:text-slate-400 shrink-0">
        <div className="flex items-center gap-3 truncate">
          <span>
            {resolvedLang === "en" ? "Devices:" : "Thiết bị:"}{" "}
            <strong className="text-slate-800 dark:text-slate-100">
              {stats?.online_count ?? 0}/{stats?.camera_count ?? 0} Online
            </strong>
          </span>
          <span>·</span>
          <span>
            {resolvedLang === "en" ? "Recording:" : "Ghi hình:"} {stats?.active_recordings ?? 0}{" "}
            {resolvedLang === "en" ? "ch" : "kênh"}
          </span>
          <span>·</span>
          <span>
            AI Engine:{" "}
            {settings.global_ai_enabled
              ? resolvedLang === "en"
                ? "Ready"
                : "Sẵn sàng"
              : resolvedLang === "en"
              ? "Paused"
              : "Tạm dừng"}
          </span>
          <span>·</span>
          <span>
            Media Core: go2rtc{" "}
            {stats?.go2rtc_running
              ? `Online (:${stats.go2rtc_port})`
              : resolvedLang === "en"
              ? "Waiting"
              : "Chờ"}
          </span>
          {stats &&
            (stats.cpu_percent >= 85 ||
              (stats.ram_total_gb > 0 &&
                (stats.ram_used_gb / stats.ram_total_gb) * 100 >= 85)) &&
            !settings.eco_mode && (
              <>
                <span>·</span>
                <button
                  onClick={() => handleSaveSettings({ ...settings, eco_mode: true })}
                  className="px-2 py-0.5 rounded-full bg-amber-100 dark:bg-amber-950/70 text-amber-700 dark:text-amber-300 font-bold hover:bg-amber-200 transition"
                >
                  Tải cao — Bật Eco 24/7
                </button>
              </>
            )}
          {settings.eco_mode && (
            <>
              <span>·</span>
              <span className="text-emerald-600 dark:text-emerald-400 font-semibold">
                ECO 24/7 (Auto-Pause · Anti-Drift)
              </span>
            </>
          )}
        </div>
        <div className="hidden sm:flex items-center gap-2">
          <span>CCTV Manager · duyhien94k@gmail.com</span>
        </div>
      </footer>

      {/* Modals */}
      {showBroadcast && (
        <BroadcastModal
          cameras={cameras}
          onClose={() => setShowBroadcast(false)}
          onNotify={notify}
        />
      )}

      {showRoleModal && (
        <RoleModal
          activeRole={activeRole}
          editionLocked={editionLocked}
          currentUser={currentUser}
          settings={settings}
          onChangeRole={(r, uname) => {
            setActiveRole(r);
            if (uname) setCurrentUser(uname);
          }}
          onSaveSettings={handleSaveSettings}
          onClose={() => setShowRoleModal(false)}
          onNotify={notify}
        />
      )}

      {showCloseModal && (
        <CloseConfirmModal
          onMinimizeTray={async (remember) => {
            setShowCloseModal(false);
            if (remember) {
              const next = { ...settings, close_action: "minimize_tray" };
              setSettings(next);
              await api.saveAppSettings(next).catch(() => {});
            }
            await api.hideToTray().catch(() => {});
          }}
          onExitApp={async (remember) => {
            setShowCloseModal(false);
            if (remember) {
              const next = { ...settings, close_action: "exit" };
              setSettings(next);
              await api.saveAppSettings(next).catch(() => {});
            }
            await api.exitAppNow().catch(() => {});
          }}
          onCancel={() => setShowCloseModal(false)}
        />
      )}

      {/* Floating Toast Notification */}
      {toast && (
        <div className="fixed bottom-4 right-4 z-50 px-4 py-2.5 rounded-xl bg-slate-900/95 dark:bg-blue-600 text-white text-xs font-semibold shadow-lg backdrop-blur-md max-w-md">
          {toast}
        </div>
      )}
    </div>
    </I18nProvider>
  );
}
