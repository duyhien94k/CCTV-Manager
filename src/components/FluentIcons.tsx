import React from "react";

interface IconProps {
  className?: string;
}

// Vibrant Multi-Color Cyber Line-Art Icons matching Images 3 (Light) & 4 (Dark Neon Glow)

export const FluentLiveCamIcon: React.FC<IconProps> = ({ className = "w-10 h-10" }) => (
  <svg viewBox="0 0 40 40" fill="none" className={`${className} neon-ico text-blue-600 dark:text-sky-400`}>
    <rect x="4" y="13" width="21" height="16" rx="3.2" stroke="currentColor" strokeWidth="1.9" fill="currentColor" fillOpacity="0.08" />
    <path d="M25 17.5l9-4.5a1 1 0 0 1 1.5.9v13.2a1 1 0 0 1-1.5.9l-9-4.5" stroke="currentColor" strokeWidth="1.9" strokeLinejoin="round" />
    <path d="M18 7.5a6.5 6.5 0 0 1 6.5 6.5M20.5 4.5a9.5 9.5 0 0 1 7 4.5" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" />
    <text x="7.5" y="24" fill="currentColor" fontSize="6.5" fontWeight="800" fontFamily="Inter,sans-serif">LIVE</text>
  </svg>
);

export const FluentPlaybackIcon: React.FC<IconProps> = ({ className = "w-10 h-10" }) => (
  <svg viewBox="0 0 40 40" fill="none" className={`${className} neon-ico text-blue-600 dark:text-sky-400`}>
    <path d="M10.5 13A12 12 0 1 1 8.2 22.5" stroke="currentColor" strokeWidth="2" strokeLinecap="round" />
    <path d="M7.5 8.5v5.5h5.5" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" />
    <path d="M17.5 14.8l8.5 5.2-8.5 5.2v-10.4z" stroke="currentColor" strokeWidth="1.9" fill="currentColor" fillOpacity="0.12" strokeLinejoin="round" />
  </svg>
);

export const FluentAiQueryIcon: React.FC<IconProps> = ({ className = "w-10 h-10" }) => (
  <svg viewBox="0 0 40 40" fill="none" className={`${className} neon-ico text-indigo-600 dark:text-violet-400`}>
    <rect x="12" y="12" width="16" height="16" rx="3.2" stroke="currentColor" strokeWidth="1.9" fill="currentColor" fillOpacity="0.1" />
    <path d="M16 12V7M20 12V6M24 12V7M16 28v5M20 28v6M24 28v5M12 16H7M12 20H6M12 24H7M28 16h5M28 20h6M28 24h5" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" />
    <text x="15.3" y="23" fill="currentColor" fontSize="8.5" fontWeight="800" fontFamily="Inter,sans-serif">AI</text>
  </svg>
);

export const FluentVideoWallIcon: React.FC<IconProps> = ({ className = "w-10 h-10" }) => (
  <svg viewBox="0 0 40 40" fill="none" className={`${className} neon-ico text-sky-600 dark:text-sky-400`}>
    <rect x="5" y="10" width="9" height="8.5" rx="1.8" stroke="currentColor" strokeWidth="1.8" fill="currentColor" fillOpacity="0.08" />
    <rect x="15.5" y="11" width="9" height="8.5" rx="1.8" stroke="currentColor" strokeWidth="1.8" fill="currentColor" fillOpacity="0.08" />
    <rect x="26" y="10" width="9" height="8.5" rx="1.8" stroke="currentColor" strokeWidth="1.8" fill="currentColor" fillOpacity="0.08" />
    <rect x="5" y="20.5" width="9" height="8.5" rx="1.8" stroke="currentColor" strokeWidth="1.8" fill="currentColor" fillOpacity="0.08" />
    <rect x="15.5" y="21.5" width="9" height="8.5" rx="1.8" stroke="currentColor" strokeWidth="1.8" fill="currentColor" fillOpacity="0.08" />
    <rect x="26" y="20.5" width="9" height="8.5" rx="1.8" stroke="currentColor" strokeWidth="1.8" fill="currentColor" fillOpacity="0.08" />
  </svg>
);

export const FluentSpotMonitorIcon: React.FC<IconProps> = ({ className = "w-10 h-10" }) => (
  <svg viewBox="0 0 40 40" fill="none" className={`${className} neon-ico text-cyan-600 dark:text-cyan-400`}>
    <rect x="5" y="8" width="30" height="20" rx="3" stroke="currentColor" strokeWidth="1.9" fill="currentColor" fillOpacity="0.08" />
    <path d="M14 33h12M20 28v5" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round" />
    <circle cx="20" cy="18" r="4.8" stroke="currentColor" strokeWidth="1.8" />
    <path d="M20 11.5v2.5M20 22v2.5M13.5 18H16M24 18h2.5" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" />
  </svg>
);

export const FluentRecordIcon: React.FC<IconProps> = ({ className = "w-10 h-10" }) => (
  <svg viewBox="0 0 40 40" fill="none" className={`${className} neon-ico text-rose-500 dark:text-rose-400`}>
    <rect x="5" y="11" width="21" height="18" rx="3.5" stroke="currentColor" strokeWidth="1.9" fill="currentColor" fillOpacity="0.1" />
    <path d="M26 16.5l8.5-4.2a1 1 0 0 1 1.5.9v13.6a1 1 0 0 1-1.5.9L26 23.5" stroke="currentColor" strokeWidth="1.9" strokeLinejoin="round" />
    <circle cx="15.5" cy="20" r="3.6" fill="currentColor" />
  </svg>
);

export const FluentCameraConfigIcon: React.FC<IconProps> = ({ className = "w-10 h-10" }) => (
  <svg viewBox="0 0 40 40" fill="none" className={`${className} neon-ico text-blue-600 dark:text-sky-400`}>
    <path d="M6 12h17l4 4.5-4 4.5H6V12z" stroke="currentColor" strokeWidth="1.9" fill="currentColor" fillOpacity="0.1" strokeLinejoin="round" />
    <path d="M12 21v7H6M27 16.5h4.5" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round" />
    <circle cx="27" cy="26.5" r="4.5" stroke="currentColor" strokeWidth="1.8" fill="currentColor" fillOpacity="0.1" />
    <circle cx="27" cy="26.5" r="1.6" fill="currentColor" />
  </svg>
);

export const FluentNvrDeviceIcon: React.FC<IconProps> = ({ className = "w-10 h-10" }) => (
  <svg viewBox="0 0 40 40" fill="none" className={`${className} neon-ico text-blue-600 dark:text-sky-400`}>
    <rect x="5" y="14" width="30" height="14" rx="2.8" stroke="currentColor" strokeWidth="1.9" fill="currentColor" fillOpacity="0.09" />
    <path d="M5 21h30" stroke="currentColor" strokeWidth="1.6" />
    <circle cx="10.5" cy="17.5" r="1.3" fill="currentColor" />
    <circle cx="15" cy="17.5" r="1.3" fill="currentColor" />
    <path d="M21 17.5h9M10 24.5h6M24 24.5h6" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" />
  </svg>
);

export const FluentPoeSwitchIcon: React.FC<IconProps> = ({ className = "w-10 h-10" }) => (
  <svg viewBox="0 0 40 40" fill="none" className={`${className} neon-ico text-emerald-500 dark:text-emerald-400`}>
    <path d="M8 12h24l3 6v9a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2v-9l3-6z" stroke="currentColor" strokeWidth="1.9" fill="currentColor" fillOpacity="0.1" strokeLinejoin="round" />
    <path d="M5 18h30" stroke="currentColor" strokeWidth="1.6" />
    <rect x="9" y="21.5" width="4" height="4.5" rx="0.8" stroke="currentColor" strokeWidth="1.5" />
    <rect x="15" y="21.5" width="4" height="4.5" rx="0.8" stroke="currentColor" strokeWidth="1.5" />
    <rect x="21" y="21.5" width="4" height="4.5" rx="0.8" stroke="currentColor" strokeWidth="1.5" />
    <rect x="27" y="21.5" width="4" height="4.5" rx="0.8" stroke="currentColor" strokeWidth="1.5" />
  </svg>
);

export const FluentFieldToolsIcon: React.FC<IconProps> = ({ className = "w-10 h-10" }) => (
  <svg viewBox="0 0 40 40" fill="none" className={`${className} neon-ico text-amber-500 dark:text-amber-400`}>
    <path d="M29.2 9.2a6 6 0 0 0-7.6 7.6L11 27.4a2.4 2.4 0 1 0 3.4 3.4L25 20.2a6 6 0 0 0 7.6-7.6l-3.4 3.4-3-3 3-3.8z" stroke="currentColor" strokeWidth="1.9" fill="currentColor" fillOpacity="0.1" strokeLinejoin="round" />
    <path d="M9.5 10.5l5.5 5.5m9 9l5.8 5.8" stroke="currentColor" strokeWidth="2" strokeLinecap="round" />
  </svg>
);

export const FluentSadpToolIcon: React.FC<IconProps> = ({ className = "w-10 h-10" }) => (
  <svg viewBox="0 0 40 40" fill="none" className={`${className} neon-ico text-cyan-500 dark:text-cyan-400`}>
    <circle cx="20" cy="20" r="5" stroke="currentColor" strokeWidth="1.9" fill="currentColor" fillOpacity="0.12" />
    <circle cx="10" cy="11" r="3" stroke="currentColor" strokeWidth="1.8" />
    <circle cx="30" cy="11" r="3" stroke="currentColor" strokeWidth="1.8" />
    <circle cx="10" cy="29" r="3" stroke="currentColor" strokeWidth="1.8" />
    <circle cx="30" cy="29" r="3" stroke="currentColor" strokeWidth="1.8" />
    <path d="M12.5 13.2l4 3.8M27.5 13.2l-4 3.8M12.5 26.8l4-3.8M27.5 26.8l-4-3.8" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" />
  </svg>
);

export const FluentAiRoiIcon: React.FC<IconProps> = ({ className = "w-10 h-10" }) => (
  <svg viewBox="0 0 40 40" fill="none" className={`${className} neon-ico text-cyan-600 dark:text-cyan-400`}>
    <path d="M7 13V8h5M28 8h5v5M33 27v5h-5M12 32H7v-5" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" />
    <circle cx="20" cy="14" r="3" stroke="currentColor" strokeWidth="1.8" />
    <path d="M14.5 28v-6.5a3.5 3.5 0 0 1 3.5-3.5h4a3.5 3.5 0 0 1 3.5 3.5V28" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" />
    <path d="M11 20.5h18" stroke="currentColor" strokeWidth="1.6" strokeDasharray="2.5 2.5" />
  </svg>
);

export const FluentTelegramGeminiIcon: React.FC<IconProps> = ({ className = "w-10 h-10" }) => (
  <svg viewBox="0 0 40 40" fill="none" className={`${className} neon-ico text-blue-500 dark:text-sky-400`}>
    <rect x="8" y="11" width="24" height="17" rx="6" stroke="currentColor" strokeWidth="1.9" fill="currentColor" fillOpacity="0.1" />
    <path d="M20 7v4M5 19.5h3M32 19.5h3M15 28l-2 4.5 5.5-2.5" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" />
    <circle cx="15.5" cy="19.5" r="2" fill="currentColor" />
    <circle cx="24.5" cy="19.5" r="2" fill="currentColor" />
  </svg>
);

export const FluentRoleLockIcon: React.FC<IconProps> = ({ className = "w-10 h-10" }) => (
  <svg viewBox="0 0 40 40" fill="none" className={`${className} neon-ico text-violet-600 dark:text-violet-400`}>
    <path d="M12 17v-4a6 6 0 0 1 12 0v4" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round" />
    <rect x="8" y="17" width="20" height="15" rx="3.2" stroke="currentColor" strokeWidth="1.9" fill="currentColor" fillOpacity="0.1" />
    <circle cx="18" cy="23.5" r="1.8" fill="currentColor" />
    <path d="M18 25.3V28" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round" />
    <circle cx="30" cy="23" r="4" stroke="currentColor" strokeWidth="1.8" fill="currentColor" fillOpacity="0.12" />
    <path d="M26 23h-2" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" />
  </svg>
);

export const FluentEventCenterIcon: React.FC<IconProps> = ({ className = "w-10 h-10" }) => (
  <svg viewBox="0 0 40 40" fill="none" className={`${className} neon-ico text-rose-500 dark:text-rose-400`}>
    <path d="M20 8a8.5 8.5 0 0 0-8.5 8.5v5.5L9 26h22l-2.5-4v-5.5A8.5 8.5 0 0 0 20 8z" stroke="currentColor" strokeWidth="1.9" fill="currentColor" fillOpacity="0.1" strokeLinejoin="round" />
    <path d="M16.5 29a3.5 3.5 0 0 0 7 0M7 13a14 14 0 0 0 0 9M33 13a14 14 0 0 1 0 9" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" />
  </svg>
);

export const FluentSirenAlertIcon: React.FC<IconProps> = ({ className = "w-10 h-10" }) => (
  <svg viewBox="0 0 40 40" fill="none" className={`${className} neon-ico text-rose-500 dark:text-rose-400`}>
    <path d="M12.5 27v-8.5a7.5 7.5 0 1 1 15 0V27H12.5z" stroke="currentColor" strokeWidth="1.9" fill="currentColor" fillOpacity="0.12" />
    <rect x="9" y="27" width="22" height="4.5" rx="1.8" stroke="currentColor" strokeWidth="1.9" />
    <path d="M20 5v3.5M9 11l2.8 2M31 11l-2.8 2M6.5 20h3.2M30.3 20h3.2" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" />
  </svg>
);

export const FluentMcpVpnIcon: React.FC<IconProps> = ({ className = "w-10 h-10" }) => (
  <svg viewBox="0 0 40 40" fill="none" className={`${className} neon-ico text-blue-600 dark:text-blue-400`}>
    <path d="M20 6L8.5 10.8v8.4c0 7.6 4.8 13.6 11.5 15.8 6.7-2.2 11.5-8.2 11.5-15.8v-8.4L20 6z" stroke="currentColor" strokeWidth="1.9" fill="currentColor" fillOpacity="0.1" strokeLinejoin="round" />
    <path d="M14.8 20.5l3.6 3.6 7-7.2" stroke="currentColor" strokeWidth="2.1" strokeLinecap="round" strokeLinejoin="round" />
  </svg>
);

export const FluentCloudNvrIcon: React.FC<IconProps> = ({ className = "w-10 h-10" }) => (
  <svg viewBox="0 0 40 40" fill="none" className={`${className} neon-ico text-sky-500 dark:text-sky-400`}>
    <path d="M12 27.5h16.5a5.5 5.5 0 0 0 .8-10.9A7.8 7.8 0 0 0 13.5 14a6 6 0 0 0-1.5 13.5z" stroke="currentColor" strokeWidth="1.9" fill="currentColor" fillOpacity="0.09" strokeLinejoin="round" />
    <ellipse cx="20" cy="23" rx="5.5" ry="2.2" stroke="currentColor" strokeWidth="1.6" />
    <path d="M14.5 23v6c0 1.2 2.5 2.2 5.5 2.2s5.5-1 5.5-2.2v-6" stroke="currentColor" strokeWidth="1.6" />
  </svg>
);

export const FluentBroadcastIcon: React.FC<IconProps> = ({ className = "w-10 h-10" }) => (
  <svg viewBox="0 0 40 40" fill="none" className={`${className} neon-ico text-amber-500 dark:text-amber-400`}>
    <path d="M8 16h6l9.5-6.5v21L14 24H8a2 2 0 0 1-2-2v-4a2 2 0 0 1 2-2z" stroke="currentColor" strokeWidth="1.9" fill="currentColor" fillOpacity="0.1" strokeLinejoin="round" />
    <path d="M27.5 15a6.5 6.5 0 0 1 0 10M31.2 11.5a11 11 0 0 1 0 17" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round" />
  </svg>
);

export const FluentEMapIcon: React.FC<IconProps> = ({ className = "w-10 h-10" }) => (
  <svg viewBox="0 0 40 40" fill="none" className={`${className} neon-ico text-cyan-500 dark:text-cyan-400`}>
    <path d="M20 7.5a7.5 7.5 0 0 0-7.5 7.5c0 5.5 7.5 13 7.5 13s7.5-7.5 7.5-13A7.5 7.5 0 0 0 20 7.5z" stroke="currentColor" strokeWidth="1.9" fill="currentColor" fillOpacity="0.1" />
    <circle cx="20" cy="15" r="2.8" stroke="currentColor" strokeWidth="1.8" />
    <path d="M10 26.5l-3.5 5.5h27L30 26.5" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" />
  </svg>
);

export const FluentReportIcon: React.FC<IconProps> = ({ className = "w-10 h-10" }) => (
  <svg viewBox="0 0 40 40" fill="none" className={`${className} neon-ico text-blue-600 dark:text-blue-400`}>
    <path d="M7 31h26" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round" />
    <rect x="9.5" y="21" width="4.5" height="10" rx="1" stroke="currentColor" strokeWidth="1.8" fill="currentColor" fillOpacity="0.12" />
    <rect x="17.8" y="16" width="4.5" height="15" rx="1" stroke="currentColor" strokeWidth="1.8" fill="currentColor" fillOpacity="0.12" />
    <rect x="26" y="12" width="4.5" height="19" rx="1" stroke="currentColor" strokeWidth="1.8" fill="currentColor" fillOpacity="0.12" />
    <path d="M9.5 16.5L18 11l4.5 2.5L30 7.5M26.5 7.5H30V11" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" />
  </svg>
);

export const FluentDocsBookIcon: React.FC<IconProps> = ({ className = "w-10 h-10" }) => (
  <svg viewBox="0 0 40 40" fill="none" className={`${className} neon-ico text-emerald-500 dark:text-emerald-400`}>
    <path d="M7 10.5h9a4 4 0 0 1 4 4v16.5a3 3 0 0 0-3-3H7V10.5zM33 10.5h-9a4 4 0 0 0-4 4v16.5a3 3 0 0 1 3-3h10V10.5z" stroke="currentColor" strokeWidth="1.9" fill="currentColor" fillOpacity="0.1" strokeLinejoin="round" />
    <path d="M11 16h5M11 20.5h5M24 16h5M24 20.5h5" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" />
  </svg>
);
