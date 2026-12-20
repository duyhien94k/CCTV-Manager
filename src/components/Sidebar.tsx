import React from "react";
import {
  AlertTriangle,
  BarChart3,
  BookOpen,
  Disc,
  Globe,
  LayoutGrid,
  MapPin,
  Monitor,
  Puzzle,
  RotateCcw,
  Shield,
  Video,
} from "lucide-react";
import type { TabId } from "../types";
import { useI18n } from "../utils/i18n";

interface SidebarProps {
  activeTab: TabId;
  allowedTabs?: TabId[];
  onSelect: (tab: TabId) => void;
}

const ITEMS: {
  id: TabId;
  key: string;
  label: string;
  icon: React.ComponentType<{ className?: string }>;
}[] = [
  { id: "home", key: "nav.home", label: "Trang chủ", icon: LayoutGrid },
  { id: "live", key: "nav.live", label: "Giám sát", icon: Monitor },
  { id: "playback", key: "nav.playback", label: "Xem lại", icon: RotateCcw },
  { id: "cameras", key: "nav.cameras", label: "Camera", icon: Video },
  { id: "recording", key: "nav.recording", label: "Ghi hình", icon: Disc },
  { id: "ai", key: "nav.ai", label: "AI An ninh", icon: Shield },
  { id: "alerts", key: "nav.alerts", label: "Cảnh báo", icon: AlertTriangle },
  { id: "mcp_vpn", key: "nav.mcp_vpn", label: "MCP/VPN", icon: Globe },
  { id: "emap", key: "nav.emap", label: "E-Map", icon: MapPin },
  { id: "reports", key: "nav.reports", label: "Báo cáo", icon: BarChart3 },
  { id: "plugins", key: "nav.plugins", label: "Plugin", icon: Puzzle },
  { id: "docs", key: "nav.docs", label: "Tài liệu", icon: BookOpen },
];

export const Sidebar: React.FC<SidebarProps> = ({ activeTab, allowedTabs, onSelect }) => {
  const { t } = useI18n();
  const visibleItems = allowedTabs
    ? ITEMS.filter((item) => allowedTabs.includes(item.id))
    : ITEMS;

  // Ultra-clean Operator mode: hide sidebar completely when only Live view is enabled
  if (visibleItems.length <= 1) {
    return null;
  }

  // Home always stays full width; all other tabs (including Live) stay full on normal/wide windows
  // and automatically collapse to compact icons when the window is resized narrow (< 1280px).
  const isHome = activeTab === "home";

  return (
    <aside
      className={`${
        isHome
          ? "w-[136px] px-2"
          : "w-[58px] px-1.5 xl:w-[136px] xl:px-2"
      } shrink-0 ml-2.5 my-2.5 py-2.5 flex flex-col gap-1 glass-panel-floating overflow-y-auto transition-all duration-150`}
    >
      {visibleItems.map((item) => {
        const Icon = item.icon;
        const active = activeTab === item.id;
        const label = t(item.key, item.label);
        return (
          <button
            key={item.id}
            onClick={() => onSelect(item.id)}
            title={label}
            className={`w-full ${
              isHome
                ? "py-2 px-2.5 justify-start gap-2.5"
                : "py-2.5 justify-center px-0 xl:py-2 xl:px-2.5 xl:justify-start xl:gap-2.5"
            } rounded-xl flex items-center text-left transition-all ${
              active
                ? "bg-gradient-to-r from-blue-600 to-blue-500 text-white shadow-md shadow-blue-500/30 font-bold"
                : "text-slate-600 dark:text-slate-300 hover:bg-blue-50/90 dark:hover:bg-[#172543] hover:text-blue-600 dark:hover:text-sky-300 font-medium"
            }`}
          >
            <Icon className="w-4 h-4 shrink-0 stroke-[1.8]" />
            <span
              className={`text-[12px] leading-tight truncate ${
                isHome ? "inline" : "hidden xl:inline"
              }`}
            >
              {label}
            </span>
          </button>
        );
      })}
    </aside>
  );
};
