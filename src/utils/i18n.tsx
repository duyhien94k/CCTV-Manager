import React, { createContext, useContext, useEffect, useMemo } from "react";

export type LanguagePref = "auto" | "vi" | "en";
export type ResolvedLang = "vi" | "en";

export function detectSystemLocale(): string {
  if (typeof navigator === "undefined") return "vi-VN";
  return (navigator.languages && navigator.languages[0]) || navigator.language || "vi-VN";
}

export function resolveLanguage(pref?: string): ResolvedLang {
  if (pref === "vi") return "vi";
  if (pref === "en") return "en";
  const sys = detectSystemLocale().toLowerCase();
  return sys.startsWith("vi") ? "vi" : "en";
}

const EN_DICT: Record<string, string> = {
  // Sidebar
  "nav.home": "Home",
  "nav.live": "Live View",
  "nav.playback": "Playback",
  "nav.cameras": "Cameras",
  "nav.recording": "Recording",
  "nav.ai": "AI Security",
  "nav.alerts": "Alerts",
  "nav.mcp_vpn": "MCP/VPN",
  "nav.emap": "E-Map",
  "nav.reports": "Reports",
  "nav.plugins": "Plugins",
  "nav.docs": "Docs",

  // TopBar & Status bar
  "top.grid": "Grid",
  "top.webapp": "Web App",
  "top.settings": "Settings",
  "status.devices": "Devices",
  "status.recording": "Recording",
  "status.channels": "ch",
  "status.ai_ready": "Ready",
  "status.ai_paused": "Paused",
  "status.offline": "Offline",

  // HomeView
  "home.refresh": "Refresh",
  "home.open_live": "Open Live View",
  "home.sec_video": "Video Applications",
  "home.sec_control": "Monitoring & Control",
  "home.sec_integrations": "Apps & Integrations",
  "home.sec_maint": "Maintenance & Management",
  "home.sec_ops": "Operations Assistant",
  "home.recording_streams": "recording",
  "home.ai_ready": "AI - Ready (ONNX / Gemini)",
  "home.ai_paused": "AI - Paused",
  "home.tile.live": "Live View",
  "home.tile.playback": "Playback",
  "home.tile.ai_query": "AI Search",
  "home.tile.video_wall": "Video Wall",
  "home.tile.spot": "Spot Monitor",
  "home.tile.record247": "24/7 Recording",
  "home.tile.cam_mgr": "Camera Manager",
  "home.tile.nvr": "NVR / DVR",
  "home.tile.poe": "PoE Switch",
  "home.tile.field_tools": "Field Toolkit",
  "home.tile.sadp": "SADP Tools",
  "home.tile.ai_roi": "AI Security & ROI",
  "home.tile.telegram": "Telegram & Gemini",
  "home.tile.lock": "Role & Lock",
  "home.tile.events": "Event Center",
  "home.tile.alerts": "Security Alerts",
  "home.tile.mcp_vpn": "MCP & VPN",
  "home.tile.cloud_p2p": "Cloud, P2P & NVR",
  "home.tile.broadcast": "Audio Broadcast",
  "home.tile.emap": "E-Map",
  "home.tile.reports": "Security Reports",
  "home.tile.docs": "Docs & Guides",
  "home.maint.devices": "Device Manager",
  "home.maint.config": "Configuration",
  "home.maint.history": "History",
  "home.maint.roles": "Permissions",
  "home.maint.ai": "AI Settings",
  "home.maint.backup": "Backup",
  "home.ops.scan": "Scan Devices",
  "home.ops.toolkit": "Field Toolkit",
  "home.ops.sadp": "SADP Tools",
  "home.ops.add": "Add New",
  "home.ops.storage": "Storage Manager",

  // LiveView
  "live.devices_channels": "Devices & Channels",
  "live.channels_unit": "ch",
  "live.scan_lan": "Scan LAN",
  "live.add_cam": "Add Cam",
  "live.search_cam": "Search cameras...",
  "live.filter_all": "All",
  "live.filter_online": "Online",
  "live.filter_offline": "Offline",
  "live.filter_rec": "Rec",
  "live.page": "Page",
  "live.auto": "Auto",
  "live.sync": "Sync",
  "live.controls_ai": "Controls & AI",
  "live.ptz_playback": "PTZ & Playback",
  "live.none_selected": "None",
  "live.ptz_8way": "8-Way PTZ",
  "live.optical_zoom": "Optical Zoom",
  "live.speed": "Speed",
  "live.call_quick": "Quick Call",
  "live.call": "Go",
  "live.save": "Save",
  "live.auto_patrol": "Auto-Patrol PTZ",
  "live.empty_slot": "Drag channel here",

  // SettingsView
  "settings.title": "System Settings & Storage Administration",
  "settings.subtitle":
    "Hardware diagnostics, language & theme, Mobile PWA, shift presets, OSD overlay, cache & .firecfg backup.",
  "settings.refresh_all": "Refresh All",
  "settings.save_all": "Save All Settings",
  "settings.appearance_title": "Appearance, Language & Adaptive Performance",
  "settings.theme_auto": "Auto",
  "settings.theme_light": "Light",
  "settings.theme_dark": "Dark",
  "settings.language_label": "Display Language",
  "settings.language_auto": "Follow System (Auto)",
  "settings.language_vi": "Tiếng Việt",
  "settings.language_en": "English",
  "settings.language_hint_auto": "Following OS locale",
  "settings.perf_mode": "Performance Mode",
  "settings.perf_active": "Active Profile",
  "settings.tray_title": "Windows Behavior, System Tray & Startup",
  "settings.hide_tray_now": "Hide to Tray Now",
  "settings.close_action": "Action when clicking Close (X)",
  "settings.startup_title": "Launch at Windows Startup",
  "settings.startup_mode": "Window mode on startup",
};

interface I18nContextValue {
  lang: ResolvedLang;
  pref: LanguagePref;
  systemLocale: string;
  t: (key: string, viFallback: string) => string;
}

const I18nContext = createContext<I18nContextValue>({
  lang: "vi",
  pref: "auto",
  systemLocale: "vi-VN",
  t: (_k, vi) => vi,
});

export const I18nProvider: React.FC<{
  language?: string;
  children: React.ReactNode;
}> = ({ language = "auto", children }) => {
  const pref: LanguagePref =
    language === "vi" || language === "en" ? language : "auto";
  const systemLocale = detectSystemLocale();
  const lang = resolveLanguage(pref);

  useEffect(() => {
    document.documentElement.lang = lang;
  }, [lang]);

  const value = useMemo<I18nContextValue>(
    () => ({
      lang,
      pref,
      systemLocale,
      t: (key: string, viFallback: string) =>
        lang === "en" ? EN_DICT[key] || viFallback : viFallback,
    }),
    [lang, pref, systemLocale]
  );

  return <I18nContext.Provider value={value}>{children}</I18nContext.Provider>;
};

export function useI18n(): I18nContextValue {
  return useContext(I18nContext);
}
