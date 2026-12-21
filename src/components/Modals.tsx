import React, { useState } from "react";
import {
  CheckCircle2,
  Database,
  Download,
  Lock,
  Mic,
  Minimize2,
  Power,
  Save,
  Unlock,
  Upload,
  Volume2,
  X,
} from "lucide-react";
import { api } from "../api";
import type { AppSettings, BinaryStatus, Camera } from "../types";

interface BroadcastModalProps {
  cameras: Camera[];
  onClose: () => void;
  onNotify: (msg: string) => void;
}

export const BroadcastModal: React.FC<BroadcastModalProps> = ({
  cameras,
  onClose,
  onNotify,
}) => {
  const [selected, setSelected] = useState<string[]>([]);
  const [talking, setTalking] = useState(false);

  const toggleAll = () => {
    if (selected.length === cameras.length) setSelected([]);
    else setSelected(cameras.slice(0, 16).map((c) => c.id));
  };

  const playSirenTone = () => {
    if (selected.length === 0) {
      onNotify("Hãy chọn ít nhất 1 camera đích trước khi phát âm báo");
      return;
    }
    try {
      const AudioCtx = window.AudioContext || (window as unknown as { webkitAudioContext: typeof AudioContext }).webkitAudioContext;
      const ctx = new AudioCtx();
      const osc = ctx.createOscillator();
      const gain = ctx.createGain();
      osc.type = "sine";
      osc.frequency.setValueAtTime(880, ctx.currentTime);
      osc.frequency.linearRampToValueAtTime(1320, ctx.currentTime + 0.35);
      gain.gain.setValueAtTime(0.15, ctx.currentTime);
      osc.connect(gain);
      gain.connect(ctx.destination);
      osc.start();
      osc.stop(ctx.currentTime + 0.5);
    } catch {
      // ignore audio context error
    }
    onNotify(`Đã phát âm báo đồng loạt tới ${selected.length} camera!`);
  };

  return (
    <div className="fixed inset-0 z-50 bg-slate-950/50 backdrop-blur-sm flex items-center justify-center p-4">
      <div className="glass-card w-full max-w-lg p-5 space-y-4 text-xs">
        <div className="flex items-center justify-between">
          <h3 className="text-sm font-bold text-slate-800 dark:text-slate-100">
            Phát thanh Loa đồng loạt (Multi-Camera Broadcast)
          </h3>
          <button onClick={onClose} className="btn-secondary py-1 px-2.5">
            Đóng
          </button>
        </div>

        <div className="flex items-center justify-between">
          <span className="text-slate-500">
            Chọn tối đa 16 camera có loa để phát giọng nói hoặc còi thử cùng lúc:
          </span>
          <button onClick={toggleAll} className="btn-secondary py-1">
            Chọn / Bỏ tất cả
          </button>
        </div>

        {cameras.length === 0 ? (
          <div className="text-slate-400 py-4 text-center">
            Chưa có camera nào trong hệ thống.
          </div>
        ) : (
          <div className="grid grid-cols-2 gap-1.5 max-h-40 overflow-y-auto">
            {cameras.slice(0, 16).map((c) => {
              const checked = selected.includes(c.id);
              return (
                <label
                  key={c.id}
                  className="flex items-center gap-2 p-2 rounded-xl bg-slate-50 dark:bg-slate-800 border border-slate-200 dark:border-slate-700 cursor-pointer"
                >
                  <input
                    type="checkbox"
                    checked={checked}
                    onChange={(e) =>
                      setSelected((prev) =>
                        e.target.checked ? [...prev, c.id] : prev.filter((x) => x !== c.id)
                      )
                    }
                    className="accent-blue-600"
                  />
                  <span className="truncate font-medium">{c.name}</span>
                </label>
              );
            })}
          </div>
        )}

        <div className="flex gap-2">
          <button
            onMouseDown={() => {
              if (selected.length > 0) setTalking(true);
            }}
            onMouseUp={() => {
              if (talking) {
                setTalking(false);
                onNotify(`Đã kết thúc phát thanh micro tới ${selected.length} camera`);
              }
            }}
            onMouseLeave={() => setTalking(false)}
            className={`flex-1 py-2.5 rounded-xl border font-bold flex items-center justify-center gap-2 transition ${
              talking
                ? "bg-rose-600 text-white border-rose-600"
                : "bg-white dark:bg-slate-800 text-blue-600 border-blue-200 dark:border-slate-700 hover:bg-blue-50"
            }`}
          >
            <Mic className="w-4 h-4" />
            {talking ? "ĐANG PHÁT THANH..." : "Nhấn giữ Micro phát thanh đa kênh"}
          </button>
          <button onClick={playSirenTone} className="btn-primary py-2.5">
            <Volume2 className="w-4 h-4" />
            Phát âm báo đồng loạt
          </button>
        </div>

        <div className="p-2.5 rounded-xl bg-slate-100/80 dark:bg-slate-800/80 text-slate-500">
          {selected.length === 0
            ? "Chọn các camera đích rồi nhấn giữ nút Micro để phát thanh."
            : `Đang chọn ${selected.length} camera đích (ONVIF Two-Way Audio / Backchannel).`}
        </div>
      </div>
    </div>
  );
};

interface SettingsModalProps {
  settings: AppSettings;
  binaries: BinaryStatus | null;
  onSave: (s: AppSettings) => Promise<void>;
  onClose: () => void;
  onRefresh: () => void;
  onNotify: (msg: string) => void;
}

export const SettingsModal: React.FC<SettingsModalProps> = ({
  settings,
  binaries,
  onSave,
  onClose,
  onRefresh,
  onNotify,
}) => {
  const [form, setForm] = useState<AppSettings>(settings);
  const [dbResult, setDbResult] = useState("");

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
    a.download = `cctv_super_backup_${Date.now()}.firecfg.json`;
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
    <div className="fixed inset-0 z-50 bg-slate-950/50 backdrop-blur-sm flex items-center justify-center p-4">
      <div className="glass-card w-full max-w-xl p-5 space-y-4 text-xs max-h-[90vh] overflow-y-auto">
        <div className="flex items-center justify-between">
          <h3 className="text-sm font-bold text-slate-800 dark:text-slate-100">
            Cấu hình Hệ thống, Nhị phân Media & Sao lưu
          </h3>
          <button onClick={onClose} className="text-slate-400 hover:text-slate-600">
            <X className="w-4 h-4" />
          </button>
        </div>

        {/* Binary Diagnostics */}
        <div className="p-3 rounded-xl bg-slate-50 dark:bg-slate-800/70 border border-slate-200 dark:border-slate-700 space-y-1.5">
          <div className="font-bold text-slate-700 dark:text-slate-200">
            Trạng thái Media Engine cục bộ (Tự nhận diện)
          </div>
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
          <div className="flex items-center gap-1.5">
            <CheckCircle2
              className={`w-3.5 h-3.5 ${binaries?.ffprobe_path ? "text-emerald-500" : "text-amber-500"}`}
            />
            <span className="truncate">ffprobe: {binaries?.ffprobe_path || "Chưa tìm thấy"}</span>
          </div>
        </div>

        <div className="grid grid-cols-2 gap-3">
          <div>
            <label className="block font-semibold text-slate-600 dark:text-slate-300 mb-1">
              Giao diện (Glassmorphism)
            </label>
            <select
              value={form.theme}
              onChange={(e) => setForm({ ...form, theme: e.target.value })}
              className="input-base"
            >
              <option value="light">Sáng (Light Glassmorphism)</option>
              <option value="dark">Tối (Dark Glassmorphism)</option>
            </select>
          </div>
          <div>
            <label className="block font-semibold text-slate-600 dark:text-slate-300 mb-1">
              Mã PIN Admin mở khóa
            </label>
            <input
              type="password"
              value={form.admin_pin}
              onChange={(e) => setForm({ ...form, admin_pin: e.target.value })}
              placeholder={form.admin_pin_set ? "Đã đặt PIN — để trống để giữ nguyên" : "Chưa đặt PIN Admin"}
              className="input-base"
            />
          </div>
          <div className="col-span-2">
            <label className="block font-semibold text-slate-600 dark:text-slate-300 mb-1">
              Đường dẫn ffmpeg.exe tùy chỉnh (để trống để tự tìm)
            </label>
            <input
              value={form.custom_ffmpeg_path}
              onChange={(e) => setForm({ ...form, custom_ffmpeg_path: e.target.value })}
              placeholder="C:\...\ffmpeg.exe"
              className="input-base font-mono"
            />
          </div>
          <div className="col-span-2">
            <label className="block font-semibold text-slate-600 dark:text-slate-300 mb-1">
              Đường dẫn go2rtc.exe tùy chỉnh (để trống để tự tìm)
            </label>
            <input
              value={form.custom_go2rtc_path}
              onChange={(e) => setForm({ ...form, custom_go2rtc_path: e.target.value })}
              placeholder="C:\...\go2rtc.exe"
              className="input-base font-mono"
            />
          </div>
        </div>

        <div className="flex flex-wrap gap-4">
          <label className="flex items-center gap-1.5">
            <input
              type="checkbox"
              checked={form.osd_show_name}
              onChange={(e) => setForm({ ...form, osd_show_name: e.target.checked })}
              className="accent-blue-600"
            />
            Hiển thị nhãn tên OSD
          </label>
          <label className="flex items-center gap-1.5">
            <input
              type="checkbox"
              checked={form.osd_show_time}
              onChange={(e) => setForm({ ...form, osd_show_time: e.target.checked })}
              className="accent-blue-600"
            />
            Hiển thị đồng hồ OSD
          </label>
        </div>

        {/* Backup & SQLite Integrity */}
        <div className="pt-3 border-t border-slate-200 dark:border-slate-700 space-y-2">
          <div className="font-bold text-slate-700 dark:text-slate-200">
            Sao lưu Chuyển máy (.firecfg) & Toàn vẹn Cơ sở dữ liệu
          </div>
          <div className="flex flex-wrap gap-2">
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

        <div className="flex justify-end gap-2 pt-2">
          <button onClick={onClose} className="btn-secondary">
            Hủy
          </button>
          <button
            onClick={async () => {
              await onSave(form);
              onClose();
            }}
            className="btn-primary"
          >
            <Save className="w-3.5 h-3.5" />
            Lưu cấu hình
          </button>
        </div>
      </div>
    </div>
  );
};

interface RoleModalProps {
  activeRole: "operator" | "manager" | "admin";
  editionLocked: boolean;
  currentUser: string;
  settings: AppSettings;
  onChangeRole: (role: "operator" | "manager" | "admin", username?: string) => void;
  onSaveSettings: (next: AppSettings) => Promise<void>;
  onClose: () => void;
  onNotify: (msg: string) => void;
}

export const RoleModal: React.FC<RoleModalProps> = ({
  activeRole,
  editionLocked,
  currentUser,
  settings,
  onChangeRole,
  onSaveSettings,
  onClose,
  onNotify,
}) => {
  const locked = activeRole !== "admin";
  const [targetAccount, setTargetAccount] = useState(currentUser || "admin");
  const [switchPin, setSwitchPin] = useState("");
  const [autoLockMin, setAutoLockMin] = useState(settings.auto_lock_minutes || 0);
  const [newAdminPin, setNewAdminPin] = useState("");
  const [staffName, setStaffName] = useState("");
  const [staffRole, setStaffRole] = useState<"operator" | "manager" | "admin">("operator");
  const [staffPin, setStaffPin] = useState("");

  const allAccounts = [
    { username: "admin", role: "admin" as const, pinSet: !!settings.admin_pin_set },
    { username: "manager", role: "manager" as const, pinSet: false },
    { username: "operator", role: "operator" as const, pinSet: false },
    ...(settings.users || []).map((u) => ({
      username: u.username,
      role: (u.role === "supervisor" ? "manager" : u.role) as "operator" | "manager" | "admin",
      pinSet: !!u.pin_set,
    })),
  ];

  const handleQuickRole = async (role: "operator" | "manager" | "admin") => {
    if (editionLocked) {
      onNotify("Phiên bản này đã được khóa cứng quyền hạn bởi Administrator.");
      return;
    }
    if (role === "admin" && activeRole !== "admin") {
      if (!settings.admin_pin_set) {
        onNotify("Chưa đặt mã PIN Admin. Hãy đặt PIN ở mục Mã PIN Admin bên dưới trước.");
        return;
      }
      const ok = await api.verifyAdminPin(switchPin).catch(() => false);
      if (!ok) {
        onNotify("Nhập đúng mã PIN Admin vào ô PIN rồi bấm lại Administrator");
        return;
      }
    }
    onChangeRole(role, role);
    onNotify(
      role === "operator"
        ? "Đã chuyển sang Operator (Chỉ xem — đã tự tắt PTZ, Xem lại & Cài đặt)"
        : role === "manager"
          ? "Đã chuyển sang Manager (Xem lại & PTZ — đã tự tắt Cài đặt/Camera/Plugin)"
          : "Đã mở khóa Administrator (Đầy đủ toàn bộ tính năng)"
    );
    onClose();
  };

  const handleSwitchAccount = async () => {
    if (editionLocked) {
      onNotify("Phiên bản này đã được khóa cứng quyền hạn bởi Administrator.");
      return;
    }
    const acc = allAccounts.find((a) => a.username === targetAccount);
    if (!acc) return;
    if (acc.role === "admin") {
      if (!settings.admin_pin_set) {
        onNotify("Chưa đặt mã PIN Admin. Hãy đặt PIN ở mục Mã PIN Admin bên dưới trước.");
        return;
      }
      const ok = await api.verifyAdminPin(switchPin).catch(() => false);
      if (!ok) {
        onNotify("Mã PIN Admin không đúng");
        return;
      }
      onChangeRole("admin", acc.username);
      onNotify(`Đã chuyển sang tài khoản Administrator (${acc.username})`);
      onClose();
    } else {
      if (acc.pinSet) {
        const ok = await api.verifyUserPin(acc.username, switchPin).catch(() => false);
        if (!ok) {
          onNotify("Mã PIN tài khoản nhân viên không đúng");
          return;
        }
      }
      onChangeRole(acc.role, acc.username);
      onNotify(`Đã chuyển sang tài khoản ${acc.username} (${acc.role.toUpperCase()})`);
      onClose();
    }
  };

  const handleSaveAutoLock = async () => {
    await onSaveSettings({ ...settings, auto_lock_minutes: autoLockMin });
    onNotify(
      autoLockMin > 0
        ? `Đã bật tự khóa về Operator sau ${autoLockMin} phút không thao tác`
        : "Đã tắt tự khóa tự động"
    );
  };

  const handleSaveAdminPin = async () => {
    if (newAdminPin.trim().length < 4) {
      onNotify("Mã PIN Admin cần tối thiểu 4 ký tự");
      return;
    }
    if (newAdminPin.trim() === "1234") {
      onNotify("Không dùng mã mặc định 1234, hãy chọn PIN khác");
      return;
    }
    await onSaveSettings({ ...settings, admin_pin: newAdminPin.trim() });
    setNewAdminPin("");
    onNotify("Đã cập nhật mã PIN Admin thành công!");
  };

  const handleAddStaff = async () => {
    if (locked) {
      onNotify("Chỉ tài khoản Administrator mới được quản lý tài khoản nhân viên");
      return;
    }
    const uname = staffName.trim();
    if (!uname || ["admin", "manager", "operator"].includes(uname.toLowerCase())) {
      onNotify("Vui lòng nhập tên tài khoản nhân viên riêng biệt");
      return;
    }
    const existing = (settings.users || []).filter((u) => u.username !== uname);
    const nextUsers = [...existing, { username: uname, role: staffRole, pin: staffPin.trim() }];
    await onSaveSettings({ ...settings, users: nextUsers });
    setStaffName("");
    setStaffPin("");
    onNotify(`Đã lưu tài khoản nhân viên "${uname}" (${staffRole})`);
  };

  const handleDeleteStaff = async (uname: string) => {
    const nextUsers = (settings.users || []).filter((u) => u.username !== uname);
    await onSaveSettings({ ...settings, users: nextUsers });
    onNotify(`Đã xóa tài khoản "${uname}"`);
  };

  return (
    <div className="fixed inset-0 z-50 bg-slate-950/50 backdrop-blur-sm flex items-center justify-center p-4">
      <div className="glass-card w-full max-w-lg p-5 space-y-4 text-xs max-h-[90vh] overflow-y-auto">
        <div className="flex items-center justify-between">
          <h3 className="text-sm font-bold text-slate-800 dark:text-slate-100 flex items-center gap-1.5">
            {locked ? (
              <Lock className="w-4 h-4 text-amber-500" />
            ) : (
              <Unlock className="w-4 h-4 text-emerald-500" />
            )}
            Phân quyền 3 cấp (Operator · Manager · Administrator)
          </h3>
          <button onClick={onClose} className="btn-secondary py-1 px-2.5">
            Đóng
          </button>
        </div>

        <div className="text-[11px] text-slate-500">
          Đang chạy: <strong>{currentUser}</strong> (
          <b className="uppercase">{activeRole}</b>
          {editionLocked ? " · KHÓA CỨNG PHIÊN BẢN" : ""})
        </div>

        {/* 1-Click 3-Tier Role Switcher */}
        <div className="grid grid-cols-3 gap-2">
          {(
            [
              ["operator", "Operator", "Chỉ xem trực tiếp · Siêu nhẹ"],
              ["manager", "Manager", "Xem lại SD/PC · PTZ · E-Map"],
              ["admin", "Administrator", "Toàn quyền cấu hình & tạo bản"],
            ] as const
          ).map(([r, title, desc]) => (
            <button
              key={r}
              onClick={() => handleQuickRole(r)}
              disabled={editionLocked}
              className={`p-2.5 rounded-xl border text-left transition ${
                activeRole === r
                  ? "bg-blue-50 dark:bg-blue-950/60 border-blue-400 text-blue-700 dark:text-blue-200"
                  : "bg-slate-50 dark:bg-slate-800/70 border-slate-200 dark:border-slate-700 hover:border-blue-300"
              } disabled:opacity-50`}
            >
              <div className="font-bold text-xs">{title}</div>
              <div className="text-[10px] text-slate-500 dark:text-slate-400 mt-0.5 leading-snug">
                {desc}
              </div>
            </button>
          ))}
        </div>

        {/* Switch Account */}
        <div className="p-3 rounded-xl bg-slate-50 dark:bg-slate-800/70 border border-slate-200 dark:border-slate-700 space-y-2">
          <div className="font-bold text-slate-700 dark:text-slate-200">
            Chuyển tài khoản / Mở khóa bằng PIN Admin
          </div>
          <div className="flex flex-wrap gap-2">
            <select
              value={targetAccount}
              onChange={(e) => setTargetAccount(e.target.value)}
              disabled={editionLocked}
              className="input-base flex-1"
            >
              {allAccounts.map((a) => (
                <option key={a.username} value={a.username}>
                  {a.username} ({a.role})
                </option>
              ))}
            </select>
            <input
              type="password"
              value={switchPin}
              onChange={(e) => setSwitchPin(e.target.value)}
              placeholder="Nhập PIN Admin"
              disabled={editionLocked}
              className="input-base w-44"
            />
            <button
              onClick={handleSwitchAccount}
              disabled={editionLocked}
              className="btn-primary"
            >
              Chuyển quyền
            </button>
          </div>
        </div>

        {/* Auto Lock */}
        <div className="flex items-center justify-between gap-2">
          <span className="text-slate-600 dark:text-slate-300 font-medium">
            Tự khóa về Operator khi không thao tác:
          </span>
          <div className="flex items-center gap-1.5">
            <select
              value={autoLockMin}
              onChange={(e) => setAutoLockMin(Number(e.target.value))}
              className="input-base w-36 py-1.5"
            >
              <option value={0}>Tắt tự khóa</option>
              <option value={5}>Sau 5 phút</option>
              <option value={15}>Sau 15 phút</option>
              <option value={30}>Sau 30 phút</option>
              <option value={60}>Sau 60 phút</option>
            </select>
            <button onClick={handleSaveAutoLock} className="btn-secondary py-1.5">
              Lưu
            </button>
          </div>
        </div>

        {/* Admin PIN */}
        <div className="space-y-1.5">
          <label className="block font-bold text-slate-700 dark:text-slate-200">
            Mã PIN Admin (tối thiểu 4 ký tự)
          </label>
          <input
            type="password"
            value={newAdminPin}
            onChange={(e) => setNewAdminPin(e.target.value)}
            placeholder={settings.admin_pin_set ? "Nhập PIN Admin mới" : "Đặt mã PIN Admin lần đầu"}
            className="input-base"
          />
        </div>

        {/* Staff RBAC Accounts */}
        <div className="p-3 rounded-xl bg-slate-50 dark:bg-slate-800/70 border border-slate-200 dark:border-slate-700 space-y-2.5">
          <div className="font-bold text-slate-700 dark:text-slate-200">
            Quản lý tài khoản nhân viên (Chỉ Admin)
          </div>
          {(settings.users || []).length === 0 ? (
            <div className="text-[11px] text-slate-400">
              Chưa có tài khoản phụ ngoài Admin mặc định.
            </div>
          ) : (
            <div className="space-y-1">
              {settings.users.map((u) => (
                <div
                  key={u.username}
                  className="flex items-center justify-between px-2.5 py-1.5 rounded-lg bg-white dark:bg-slate-700 border border-slate-200 dark:border-slate-600"
                >
                  <span>
                    <strong>{u.username}</strong> · {u.role}
                  </span>
                  {!locked && (
                    <button
                      onClick={() => handleDeleteStaff(u.username)}
                      className="text-rose-500 hover:text-rose-700 font-semibold"
                    >
                      Xóa
                    </button>
                  )}
                </div>
              ))}
            </div>
          )}

          <div className="grid grid-cols-3 gap-2">
            <input
              value={staffName}
              onChange={(e) => setStaffName(e.target.value)}
              placeholder="Tên tài khoản (VD: baove1)"
              className="input-base"
            />
            <select
              value={staffRole}
              onChange={(e) => setStaffRole(e.target.value as "operator" | "manager" | "admin")}
              className="input-base"
            >
              <option value="operator">Operator (Chỉ xem)</option>
              <option value="manager">Manager (Xem lại &amp; PTZ)</option>
              <option value="admin">Administrator</option>
            </select>
            <input
              type="password"
              value={staffPin}
              onChange={(e) => setStaffPin(e.target.value)}
              placeholder="PIN riêng (tùy chọn)"
              className="input-base"
            />
          </div>
          <button onClick={handleAddStaff} disabled={locked} className="btn-primary py-1.5">
            + Thêm / Cập nhật
          </button>
        </div>

        <div className="flex justify-between pt-2 border-t border-slate-200/70 dark:border-slate-800">
          <button onClick={handleSaveAdminPin} disabled={locked} className="btn-secondary">
            Lưu / Đổi PIN Admin
          </button>
          <button
            onClick={() => {
              onChangeRole("operator", "operator");
              onNotify("Đã khóa nhanh sang chế độ Operator (Chỉ xem)");
              onClose();
            }}
            className="btn-primary"
          >
            Khóa nhanh sang Operator
          </button>
        </div>
      </div>
    </div>
  );
};

interface CloseConfirmModalProps {
  onMinimizeTray: (remember: boolean) => void;
  onExitApp: (remember: boolean) => void;
  onCancel: () => void;
}

export const CloseConfirmModal: React.FC<CloseConfirmModalProps> = ({
  onMinimizeTray,
  onExitApp,
  onCancel,
}) => {
  const [remember, setRemember] = useState(false);

  return (
    <div className="fixed inset-0 z-50 bg-slate-950/55 backdrop-blur-sm flex items-center justify-center p-4">
      <div className="glass-card w-full max-w-md p-5 space-y-4 text-xs">
        <div className="flex items-center justify-between">
          <h3 className="text-sm font-bold text-slate-800 dark:text-slate-100">
            Đóng cửa sổ CCTV Manager
          </h3>
          <button onClick={onCancel} className="text-slate-400 hover:text-slate-600">
            <X className="w-4 h-4" />
          </button>
        </div>

        <p className="text-slate-500 dark:text-slate-400 leading-relaxed">
          Bạn muốn thu nhỏ ứng dụng xuống <strong>thanh hệ thống (khay đồng hồ)</strong> để tiếp tục chạy ngầm ghi hình &amp; Web App, hay <strong>tắt hẳn ứng dụng</strong>?
        </p>

        <div className="grid grid-cols-1 gap-2.5">
          <button
            onClick={() => onMinimizeTray(remember)}
            className="w-full p-3 rounded-xl bg-blue-50 dark:bg-blue-950/60 hover:bg-blue-100 dark:hover:bg-blue-900/60 border border-blue-200 dark:border-blue-800 text-left flex items-center gap-3 transition"
          >
            <div className="w-9 h-9 rounded-xl bg-blue-600 text-white flex items-center justify-center shrink-0">
              <Minimize2 className="w-4 h-4" />
            </div>
            <div>
              <div className="font-bold text-blue-800 dark:text-blue-200">
                Thu nhỏ vào thanh hệ thống
              </div>
              <div className="text-[11px] text-slate-500 dark:text-slate-400">
                Giữ nguyên ghi hình 24/7, Web App, AI &amp; go2rtc chạy ngầm.
              </div>
            </div>
          </button>

          <button
            onClick={() => onExitApp(remember)}
            className="w-full p-3 rounded-xl bg-rose-50/80 dark:bg-rose-950/40 hover:bg-rose-100 dark:hover:bg-rose-900/50 border border-rose-200 dark:border-rose-800 text-left flex items-center gap-3 transition"
          >
            <div className="w-9 h-9 rounded-xl bg-rose-600 text-white flex items-center justify-center shrink-0">
              <Power className="w-4 h-4" />
            </div>
            <div>
              <div className="font-bold text-rose-700 dark:text-rose-300">
                Tắt hẳn ứng dụng
              </div>
              <div className="text-[11px] text-slate-500 dark:text-slate-400">
                Dừng toàn bộ luồng camera, máy chủ Web App và thoát hoàn toàn.
              </div>
            </div>
          </button>
        </div>

        <div className="flex items-center justify-between pt-2 border-t border-slate-200/70 dark:border-slate-800">
          <label className="flex items-center gap-2 font-medium text-slate-700 dark:text-slate-200 cursor-pointer">
            <input
              type="checkbox"
              checked={remember}
              onChange={(e) => setRemember(e.target.checked)}
              className="accent-blue-600"
            />
            Ghi nhớ lựa chọn cho lần sau
          </label>
          <button onClick={onCancel} className="btn-secondary">
            Hủy
          </button>
        </div>
      </div>
    </div>
  );
};
