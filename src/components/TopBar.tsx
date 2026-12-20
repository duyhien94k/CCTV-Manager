import React, { useEffect, useRef, useState } from "react";
import {
  Bell,
  ChevronDown,
  Globe,
  LayoutGrid,
  Lock,
  Maximize2,
  Minimize2,
  Monitor,
  Moon,
  PanelLeft,
  Radio,
  Settings,
  Sun,
  User,
} from "lucide-react";
import brandLogoDark from "../assets/brand-logo-dark.png";
import brandLogoLight from "../assets/brand-logo-light.png";
import type { GridLayoutId, SystemStats, TabId } from "../types";
import type { RoleCapabilities } from "../utils/permissions";
import { useI18n } from "../utils/i18n";

const LAYOUT_OPTIONS: { id: GridLayoutId; label: string; desc: string }[] = [
  { id: "1", label: "1 ô", desc: "Toàn khung 1×1" },
  { id: "4", label: "4 ô", desc: "Lưới 2×2" },
  { id: "1+5", label: "1+5 ô", desc: "1 chính + 5 phụ" },
  { id: "1+7", label: "1+7 ô", desc: "1 chính + 7 phụ" },
  { id: "9", label: "9 ô", desc: "Lưới 3×3" },
  { id: "1+12", label: "1+12 ô", desc: "1 chính + 12 phụ" },
  { id: "16", label: "16 ô", desc: "Lưới 4×4" },
  { id: "25", label: "25 ô", desc: "Lưới 5×5" },
  { id: "35", label: "35 ô", desc: "Lưới 7×5" },
  { id: "64", label: "64 ô", desc: "Lưới 8×8 tường màn hình" },
];

interface TopBarProps {
  activeTab: TabId;
  layout: GridLayoutId;
  onChangeLayout: (l: GridLayoutId) => void;
  autoTour: boolean;
  onToggleAutoTour: () => void;
  tourInterval: number;
  onChangeTourInterval: (v: number) => void;
  ecoMode: boolean;
  onToggleEcoMode: () => void;
  stats: SystemStats | null;
  unreadAlerts: number;
  roleCaps: RoleCapabilities;
  editionLocked: boolean;
  theme: string;
  isFullscreen: boolean;
  sidebarCollapsed: boolean;
  onToggleSidebar: () => void;
  onToggleTheme: () => void;
  onOpenWebApp: () => void;
  onOpenBroadcast: () => void;
  onOpenRoleModal: () => void;
  onOpenSettings: () => void;
  onToggleFullscreen: () => void;
  onGoAlerts: () => void;
}

export const TopBar: React.FC<TopBarProps> = ({
  activeTab,
  layout,
  onChangeLayout,
  autoTour,
  onToggleAutoTour,
  tourInterval,
  onChangeTourInterval,
  ecoMode,
  onToggleEcoMode,
  stats,
  unreadAlerts,
  roleCaps,
  editionLocked,
  theme,
  isFullscreen,
  onToggleSidebar,
  onToggleTheme,
  onOpenWebApp,
  onOpenBroadcast,
  onOpenRoleModal,
  onOpenSettings,
  onToggleFullscreen,
  onGoAlerts,
}) => {
  const { t } = useI18n();
  const [clock, setClock] = useState("");
  const [layoutMenuOpen, setLayoutMenuOpen] = useState(false);
  const layoutMenuRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    const onDocClick = (e: MouseEvent) => {
      if (layoutMenuRef.current && !layoutMenuRef.current.contains(e.target as Node)) {
        setLayoutMenuOpen(false);
      }
    };
    document.addEventListener("mousedown", onDocClick);
    return () => document.removeEventListener("mousedown", onDocClick);
  }, []);

  useEffect(() => {
    const tick = () => {
      const now = new Date();
      setClock(
        now.toLocaleTimeString("vi-VN", {
          hour: "2-digit",
          minute: "2-digit",
          second: "2-digit",
          hour12: false,
        })
      );
    };
    tick();
    const id = setInterval(tick, 1000);
    return () => clearInterval(id);
  }, []);

  const cpu = stats ? stats.cpu_percent.toFixed(1) : "0.0";
  const ram = stats
    ? `${stats.ram_used_gb.toFixed(1)}/${stats.ram_total_gb.toFixed(1)}G`
    : "0.0/0.0G";
  const disk = stats ? `${Math.round(stats.disk_free_gb)}G` : "0G";
  const streams = stats?.active_streams ?? 0;
  const cams = stats?.camera_count ?? 0;

  const themeTitle =
    theme === "auto"
      ? "Giao diện: Tự động theo hệ thống (nhấn để chuyển Sáng)"
      : theme === "light"
      ? "Giao diện: Sáng (nhấn để chuyển Tối)"
      : "Giao diện: Tối (nhấn để chuyển Tự động)";

  return (
    <header className="h-[52px] px-3 flex items-center justify-between gap-2 bg-white/90 dark:bg-[#0c1425]/95 border-b border-[#dce6f5] dark:border-[#1c2d4e] shrink-0 z-30 overflow-visible">
      {/* Left: Dual Theme Squircle Brand Logo & Layout Picker — NEVER shrinks/overlaps */}
      <div className="flex items-center gap-2 shrink-0">
        {activeTab === "live" && (
          <button
            onClick={onToggleSidebar}
            title="Ẩn/hiện cột thiết bị"
            className="w-8 h-8 rounded-xl glass-pill flex items-center justify-center text-slate-600 dark:text-slate-300 hover:border-blue-400 shrink-0 transition"
          >
            <PanelLeft className="w-4 h-4" />
          </button>
        )}

        <div className="flex items-center gap-2 shrink-0">
          <img
            src={brandLogoLight}
            alt="CCTV Manager"
            className="w-8 h-8 object-contain shrink-0 block dark:hidden drop-shadow-sm"
          />
          <img
            src={brandLogoDark}
            alt="CCTV Manager"
            className="w-8 h-8 object-contain shrink-0 hidden dark:block drop-shadow-sm"
          />
          <div className="hidden sm:flex flex-col leading-tight whitespace-nowrap">
            <span className="text-[13.5px] font-extrabold tracking-tight text-slate-800 dark:text-white">
              CCTV Manager
            </span>
            <span className="hidden xl:block text-[9.5px] font-medium text-slate-500 dark:text-slate-400">
              Camera Management
            </span>
          </div>
        </div>

        {activeTab === "live" && (
          <div ref={layoutMenuRef} className="relative shrink-0">
            <button
              onClick={() => setLayoutMenuOpen((v) => !v)}
              title="Chọn bố cục lưới camera"
              className="h-8 px-2.5 rounded-xl bg-blue-50 dark:bg-blue-950/60 hover:bg-blue-100 dark:hover:bg-blue-900/60 border border-blue-200 dark:border-blue-800 text-blue-700 dark:text-sky-300 text-[11px] font-bold flex items-center gap-1 whitespace-nowrap transition"
            >
              <LayoutGrid className="w-3.5 h-3.5 shrink-0" />
              <span>{t("top.grid", "Lưới")} {layout}</span>
              <ChevronDown
                className={`w-3.5 h-3.5 shrink-0 transition-transform ${
                  layoutMenuOpen ? "rotate-180" : ""
                }`}
              />
            </button>

            {layoutMenuOpen && (
              <div className="absolute left-0 top-10 w-52 p-1.5 rounded-2xl bg-white/95 dark:bg-[#101a30]/95 backdrop-blur-xl border border-slate-200 dark:border-[#23375e] shadow-xl z-50 space-y-0.5">
                <div className="px-2.5 py-1 text-[10px] font-bold uppercase tracking-wider text-slate-400">
                  Chia ô Giám sát
                </div>
                {LAYOUT_OPTIONS.map((opt) => {
                  const active = layout === opt.id;
                  return (
                    <button
                      key={opt.id}
                      onClick={() => {
                        onChangeLayout(opt.id);
                        setLayoutMenuOpen(false);
                      }}
                      className={`w-full flex items-center justify-between px-2.5 py-1.5 rounded-xl text-xs transition ${
                        active
                          ? "bg-blue-600 text-white font-bold shadow-sm"
                          : "text-slate-700 dark:text-slate-200 hover:bg-blue-50 dark:hover:bg-[#1a2947]"
                      }`}
                    >
                      <span>{opt.label}</span>
                      <span className={`text-[10px] ${active ? "text-blue-100" : "text-slate-400"}`}>
                        {opt.desc}
                      </span>
                    </button>
                  );
                })}
              </div>
            )}
          </div>
        )}
      </div>

      {/* Center: Auto-tour + Interval + Eco Mode — smart breakpoints prevent any overlap */}
      <div className="hidden md:flex items-center gap-1.5 shrink-0">
        <button
          onClick={onToggleAutoTour}
          title="Tự động xoay trang camera theo chu kỳ"
          className={`hidden xl:inline-flex items-center gap-1.5 px-2.5 py-1 rounded-full text-[11px] font-semibold border whitespace-nowrap transition ${
            autoTour
              ? "bg-blue-50 dark:bg-blue-950/70 border-blue-300 dark:border-blue-600 text-blue-700 dark:text-sky-300"
              : "bg-blue-50/70 dark:bg-[#13203b] border-blue-200/80 dark:border-[#243b69] text-blue-700 dark:text-sky-300 hover:border-blue-400"
          }`}
        >
          <span
            className={`w-1.5 h-1.5 rounded-full shrink-0 ${
              autoTour ? "bg-blue-500 animate-pulse" : "bg-blue-500/70"
            }`}
          />
          Auto-tour
        </button>

        <div
          className="hidden xl:flex items-center gap-0.5 px-1.5 py-0.5 rounded-full glass-pill text-[11px] whitespace-nowrap"
          title="Thời gian tự động chuyển trang Auto-tour (5–120 giây)"
        >
          <button
            type="button"
            onClick={() => onChangeTourInterval(Math.max(5, tourInterval - 1))}
            className="w-4 h-4 rounded-full flex items-center justify-center text-slate-500 dark:text-slate-400 hover:text-slate-900 dark:hover:text-white font-bold transition"
          >
            −
          </button>
          <input
            type="number"
            min={5}
            max={120}
            value={tourInterval}
            onChange={(e) =>
              onChangeTourInterval(Math.min(120, Math.max(5, Number(e.target.value) || 15)))
            }
            className="no-spinner w-6 bg-transparent text-center font-bold tabular-nums text-slate-700 dark:text-slate-100 focus:outline-none"
          />
          <span className="text-slate-400 text-[10px] mr-0.5">s</span>
          <button
            type="button"
            onClick={() => onChangeTourInterval(Math.min(120, tourInterval + 1))}
            className="w-4 h-4 rounded-full flex items-center justify-center text-slate-500 dark:text-slate-400 hover:text-slate-900 dark:hover:text-white font-bold transition"
          >
            +
          </button>
        </div>

        <button
          onClick={onToggleEcoMode}
          title="Tự động chuyển luồng Sub (SD) tiết kiệm GPU/CPU 24/7"
          className={`flex items-center gap-1.5 px-2.5 py-1 rounded-full text-[11px] font-bold tracking-wide border whitespace-nowrap transition ${
            ecoMode
              ? "bg-emerald-100 dark:bg-emerald-950/80 border-emerald-400 dark:border-emerald-600 text-emerald-700 dark:text-emerald-300"
              : "bg-emerald-50 dark:bg-[#0d2723] border-emerald-200 dark:border-emerald-800/80 text-emerald-700 dark:text-emerald-400 hover:border-emerald-400"
          }`}
        >
          <span
            className={`w-1.5 h-1.5 rounded-full shrink-0 ${
              ecoMode ? "bg-emerald-500 animate-pulse" : "bg-emerald-500"
            }`}
          />
          <span className="hidden xl:inline">FIRE 24/7 ECO MODE</span>
          <span className="xl:hidden">ECO 24/7</span>
        </button>
      </div>

      {/* Right: Telemetry + Clock + Utility Actions */}
      <div className="flex items-center gap-1 shrink-0">
        <div className="hidden lg:flex items-center gap-1 text-[11px] whitespace-nowrap">
          <span className="px-2 py-1 glass-pill font-medium text-slate-600 dark:text-slate-300">
            CPU <span className="font-bold text-slate-900 dark:text-white">{cpu}%</span>
          </span>
          <span className="px-2 py-1 glass-pill font-medium text-slate-600 dark:text-slate-300">
            RAM <span className="font-bold text-slate-900 dark:text-white">{ram}</span>
          </span>
          <span className="hidden 2xl:inline-flex px-2 py-1 glass-pill font-medium text-slate-600 dark:text-slate-300">
            Disk <span className="font-bold text-slate-900 dark:text-white ml-1">{disk}</span>
          </span>
          <span className="hidden 2xl:inline-flex px-2 py-1 glass-pill font-medium text-slate-600 dark:text-slate-300">
            Luồng <span className="font-bold text-slate-900 dark:text-white ml-1">{streams}</span>
          </span>
          <span className="hidden xl:inline-flex px-2 py-1 glass-pill font-medium text-slate-600 dark:text-slate-300">
            Cam <span className="font-bold text-slate-900 dark:text-white ml-1">{cams}</span>
          </span>
        </div>

        <span className="hidden sm:inline text-xs font-bold tabular-nums text-slate-800 dark:text-slate-100 px-1 whitespace-nowrap">
          {clock}
        </span>

        {roleCaps.canAlerts && (
          <button
            onClick={onGoAlerts}
            title="Cảnh báo & Sự kiện"
            className="relative w-8 h-8 rounded-xl glass-pill flex items-center justify-center text-slate-600 dark:text-slate-300 hover:border-blue-400 shrink-0 transition"
          >
            <Bell className="w-3.5 h-3.5" />
            {unreadAlerts > 0 && (
              <span className="absolute -top-0.5 -right-0.5 min-w-[16px] h-4 px-1 rounded-full bg-rose-500 text-white text-[9px] font-bold flex items-center justify-center">
                {unreadAlerts > 99 ? "99+" : unreadAlerts}
              </span>
            )}
          </button>
        )}

        {roleCaps.canWebApp && (
          <button
            onClick={onOpenWebApp}
            title="Mở giao diện Web App / Mobile PWA trên trình duyệt"
            className="h-8 px-2 2xl:px-2.5 rounded-xl bg-blue-50/90 dark:bg-[#132242] border border-blue-200 dark:border-[#243d6e] flex items-center gap-1.5 text-[11px] font-semibold text-blue-700 dark:text-sky-300 hover:border-blue-400 shrink-0 whitespace-nowrap transition"
          >
            <Globe className="w-3.5 h-3.5 shrink-0" />
            <span className="hidden 2xl:inline">Web App</span>
          </button>
        )}

        {roleCaps.canBroadcast && (
          <button
            onClick={onOpenBroadcast}
            title="Phát thanh Loa đồng loạt (Multi-Camera Broadcast)"
            className="w-8 h-8 rounded-xl glass-pill flex items-center justify-center text-slate-600 dark:text-slate-300 hover:border-blue-400 shrink-0 transition"
          >
            <Radio className="w-3.5 h-3.5" />
          </button>
        )}

        <button
          onClick={onToggleTheme}
          title={themeTitle}
          className="w-8 h-8 rounded-xl glass-pill flex items-center justify-center text-slate-600 dark:text-sky-300 hover:border-blue-400 shrink-0 transition"
        >
          {theme === "auto" ? (
            <Monitor className="w-3.5 h-3.5 text-blue-600 dark:text-sky-400" />
          ) : theme === "dark" ? (
            <Moon className="w-3.5 h-3.5 text-sky-400" />
          ) : (
            <Sun className="w-3.5 h-3.5 text-amber-500" />
          )}
        </button>

        {roleCaps.canSettings && (
          <button
            onClick={onOpenSettings}
            title="Cấu hình Hệ thống, Sao lưu & Tạo Phiên bản"
            className="w-8 h-8 rounded-xl glass-pill flex items-center justify-center text-slate-600 dark:text-slate-300 hover:border-blue-400 shrink-0 transition"
          >
            <Settings className="w-3.5 h-3.5" />
          </button>
        )}

        <button
          onClick={onToggleFullscreen}
          title="Toàn màn hình"
          className="w-8 h-8 rounded-xl glass-pill flex items-center justify-center text-slate-600 dark:text-slate-300 hover:border-blue-400 shrink-0 transition"
        >
          {isFullscreen ? <Minimize2 className="w-3.5 h-3.5" /> : <Maximize2 className="w-3.5 h-3.5" />}
        </button>

        <button
          onClick={onOpenRoleModal}
          title={
            editionLocked
              ? `Phiên bản khóa cứng: ${roleCaps.fullLabel}`
              : `Phân quyền: ${roleCaps.fullLabel} (bấm để chuyển quyền)`
          }
          className="h-8 px-2.5 rounded-xl glass-pill flex items-center gap-1.5 text-[11px] font-semibold text-slate-700 dark:text-slate-200 hover:border-blue-400 shrink-0 whitespace-nowrap transition"
        >
          {roleCaps.role !== "admin" ? (
            <Lock className="w-3.5 h-3.5 text-amber-500 shrink-0" />
          ) : (
            <User className="w-3.5 h-3.5 text-slate-500 dark:text-slate-300 shrink-0" />
          )}
          <span>{roleCaps.shortLabel}</span>
        </button>
      </div>
    </header>
  );
};
