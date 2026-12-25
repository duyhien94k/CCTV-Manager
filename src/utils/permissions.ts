import type { TabId } from "../types";

export type UserRole = "operator" | "manager" | "admin";

export interface RoleCapabilities {
  role: UserRole;
  shortLabel: string;
  fullLabel: string;
  allowedTabs: TabId[];
  canPtz: boolean;
  canPlayback: boolean;
  canRecord: boolean;
  canTalkback: boolean;
  canBroadcast: boolean;
  canAi: boolean;
  canManageDevices: boolean;
  canWebApp: boolean;
  canAlerts: boolean;
  canSettings: boolean;
}

export function normalizeRole(raw?: string | null): UserRole {
  const v = (raw || "").toLowerCase().trim();
  if (v === "operator") return "operator";
  if (v === "manager" || v === "supervisor") return "manager";
  return "admin";
}

export function getRoleCapabilities(role: UserRole): RoleCapabilities {
  switch (role) {
    case "operator":
      return {
        role: "operator",
        shortLabel: "Operator",
        fullLabel: "Operator (Chỉ xem)",
        allowedTabs: ["live"],
        canPtz: false,
        canPlayback: false,
        canRecord: false,
        canTalkback: false,
        canBroadcast: false,
        canAi: false,
        canManageDevices: false,
        canWebApp: false,
        canAlerts: false,
        canSettings: false,
      };
    case "manager":
      return {
        role: "manager",
        shortLabel: "Manager",
        fullLabel: "Manager (Xem lại & PTZ)",
        allowedTabs: ["home", "live", "playback", "emap", "reports", "docs"],
        canPtz: true,
        canPlayback: true,
        canRecord: false,
        canTalkback: true,
        canBroadcast: true,
        canAi: false,
        canManageDevices: false,
        canWebApp: false,
        canAlerts: false,
        canSettings: false,
      };
    default:
      return {
        role: "admin",
        shortLabel: "Admin",
        fullLabel: "Administrator (Đầy đủ)",
        allowedTabs: [
          "home",
          "live",
          "playback",
          "cameras",
          "recording",
          "ai",
          "alerts",
          "mcp_vpn",
          "emap",
          "reports",
          "plugins",
          "docs",
          "settings",
        ],
        canPtz: true,
        canPlayback: true,
        canRecord: true,
        canTalkback: true,
        canBroadcast: true,
        canAi: true,
        canManageDevices: true,
        canWebApp: true,
        canAlerts: true,
        canSettings: true,
      };
  }
}
