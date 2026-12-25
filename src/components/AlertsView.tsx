import React, { useEffect, useState } from "react";
import { BellRing, CheckCircle2, KeyRound, RefreshCw, Save, Send, Trash2, VolumeX } from "lucide-react";
import { api } from "../api";
import { stopLocalAlarm, triggerLocalAlarm } from "../utils/localAlarm";
import type { AlertConfig, Camera } from "../types";

interface AlertsViewProps {
  cameras: Camera[];
  onNotify: (msg: string) => void;
}

const DEFAULT_ALERT: AlertConfig = {
  gemini_api_key: "",
  gemini_tier_mode: "auto_flash_lite_to_flash",
  gemini_daily_limit: 300,
  gemini_per_cam_limit: 45,
  gemini_concurrency: 2,
  gemini_cooldown_sec: 20,
  gemini_auto_new_cam: false,
  gemini_camera_ids: [],
  gemini_today_used: 0,
  telegram_bot_token: "",
  telegram_chat_id: "",
  telegram_clip_sec: 15,
  telegram_urgent_repeat_sec: 0,
  telegram_cooldown_sec: 20,
  telegram_enabled: false,
  telegram_fallback_text: true,
  telegram_attach_media: true,
  quiet_hours_enabled: false,
  quiet_start: "23:00",
  quiet_end: "06:00",
  local_alarm_enabled: false,
  local_alarm_siren: true,
  local_alarm_tts: true,
  local_alarm_spot_monitor: false,
  local_alarm_camera_speaker: false,
  local_alarm_message: "Cảnh báo an ninh! Phát hiện xâm nhập trái phép tại khu vực giám sát.",
};

export const AlertsView: React.FC<AlertsViewProps> = ({ cameras, onNotify }) => {
  const [cfg, setCfg] = useState<AlertConfig>(DEFAULT_ALERT);
  const [geminiStatus, setGeminiStatus] = useState("Chưa cấu hình Gemini API Key.");
  const [botStatus, setBotStatus] = useState("Chưa xác minh");
  const [pairCode, setPairCode] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    api
      .getAlertConfig()
      .then((c) => {
        setCfg({ ...DEFAULT_ALERT, ...c });
        if (c.gemini_api_key) setGeminiStatus("Đã lưu Gemini API Key cục bộ.");
        if (c.telegram_bot_token) setBotStatus("Đã lưu Bot Token");
      })
      .catch(() => {});
  }, []);

  const handleSave = async () => {
    await api.saveAlertConfig(cfg);
    onNotify("Đã lưu cấu hình Gemini AI & Telegram Bot");
  };

  const handleVerifyGemini = async () => {
    setBusy(true);
    try {
      const msg = await api.verifyGeminiKey(cfg.gemini_api_key);
      setGeminiStatus(msg);
      await api.saveAlertConfig(cfg);
      onNotify(msg);
    } catch (e) {
      setGeminiStatus(String(e));
      onNotify(String(e));
    } finally {
      setBusy(false);
    }
  };

  const handleVerifyTelegram = async () => {
    setBusy(true);
    try {
      const info = await api.verifyTelegram(cfg.telegram_bot_token);
      const uname = String(info["username"] || "Bot");
      setBotStatus(`Đã xác minh: @${uname}`);
      await api.saveAlertConfig(cfg);
      onNotify(`Kết nối Telegram Bot @${uname} thành công!`);
    } catch (e) {
      setBotStatus("Lỗi xác minh");
      onNotify(String(e));
    } finally {
      setBusy(false);
    }
  };

  const handleGeneratePair = () => {
    const chars = "ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    let code = "";
    for (let i = 0; i < 6; i++) code += chars[Math.floor(Math.random() * chars.length)];
    setPairCode(code);
    onNotify(`Hãy gửi "/pair ${code}" cho bot trên Telegram rồi nhấn Kiểm tra ghép nối`);
  };

  const handleCheckPair = async () => {
    if (!pairCode) return;
    setBusy(true);
    try {
      const chatId = await api.checkTelegramPair(cfg.telegram_bot_token, pairCode);
      if (chatId) {
        const next = { ...cfg, telegram_chat_id: chatId, telegram_enabled: true };
        setCfg(next);
        await api.saveAlertConfig(next);
        setPairCode(null);
        onNotify(`Ghép nối thành công! Chat ID: ${chatId}`);
      } else {
        onNotify(`Chưa thấy lệnh /pair ${pairCode} từ Telegram. Thử lại sau vài giây.`);
      }
    } catch (e) {
      onNotify(String(e));
    } finally {
      setBusy(false);
    }
  };

  const handleSendTest = async () => {
    setBusy(true);
    try {
      const msg = await api.testTelegramSend(
        cfg.telegram_bot_token,
        cfg.telegram_chat_id,
        "<b>CCTV Manager (Tauri v2)</b>\n✅ Kết nối cảnh báo Telegram hoạt động ổn định!"
      );
      onNotify(msg);
    } catch (e) {
      onNotify(String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="h-full flex flex-col gap-3 p-4 overflow-y-auto">
      {/* Header */}
      <div className="glass-card p-4 flex flex-wrap items-center justify-between gap-2">
        <div>
          <h2 className="text-sm font-bold text-slate-800 dark:text-slate-100">
            Telegram & Gemini AI (Cảnh báo Thông minh)
          </h2>
          <p className="text-xs text-slate-500 dark:text-slate-400">
            Phân tích xác minh 2 tầng bằng Gemini (Flash-Lite → Flash), phân quyền phạm vi camera, ghép nối Telegram Bot /pair và kiểm tra tức thì.
          </p>
        </div>
        <div className="flex items-center gap-2 text-[11px]">
          <span className="px-3 py-1 glass-pill font-semibold">
            {cfg.gemini_api_key ? "Gemini Đã lưu" : "Gemini đang chờ"}
          </span>
          <span className="px-3 py-1 glass-pill font-semibold">
            {cfg.telegram_bot_token ? "Telegram Đã lưu" : "Telegram đang chờ"}
          </span>
        </div>
      </div>

      {/* Two Main Columns */}
      <div className="grid grid-cols-1 lg:grid-cols-12 gap-3">
        {/* Left: Gemini AI */}
        <div className="lg:col-span-6 space-y-3 text-xs">
          {/* 1. Gemini API Key */}
          <div className="glass-card p-4 space-y-3">
            <div className="flex items-center justify-between">
              <h3 className="font-bold text-slate-800 dark:text-slate-100">
                1. Quản lý Gemini API Key
              </h3>
              <span className="px-2.5 py-0.5 glass-pill text-[11px] font-semibold">
                Hôm nay: {cfg.gemini_today_used}/{cfg.gemini_daily_limit}
              </span>
            </div>

            <div>
              <label className="block text-slate-500 font-medium mb-1">
                Gemini API Key (lưu cục bộ SQLite)
              </label>
              <input
                type="password"
                value={cfg.gemini_api_key}
                onChange={(e) => setCfg({ ...cfg, gemini_api_key: e.target.value })}
                placeholder="AIza... (dán khóa Google AI Studio)"
                className="input-base font-mono"
              />
            </div>

            <div className="flex flex-wrap gap-2">
              <button onClick={handleVerifyGemini} disabled={busy} className="btn-primary">
                <KeyRound className="w-3.5 h-3.5" />
                Kiểm tra API Key
              </button>
              <button
                onClick={async () => {
                  const next = { ...cfg, gemini_api_key: "" };
                  setCfg(next);
                  await api.saveAlertConfig(next);
                  setGeminiStatus("Đã xóa Gemini API Key.");
                }}
                className="btn-danger"
              >
                <Trash2 className="w-3.5 h-3.5" />
                Xóa khóa
              </button>
            </div>
            <div className="text-[11px] text-slate-500">{geminiStatus}</div>
          </div>

          {/* 2. Camera Scope */}
          <div className="glass-card p-4 space-y-3">
            <div className="flex items-center justify-between">
              <h3 className="font-bold text-slate-800 dark:text-slate-100">
                2. Phạm vi sử dụng Camera
              </h3>
              <div className="flex gap-1.5">
                <button
                  onClick={() =>
                    setCfg({ ...cfg, gemini_camera_ids: cameras.map((c) => c.id) })
                  }
                  className="btn-secondary py-1"
                >
                  Chọn tất cả
                </button>
                <button
                  onClick={() => setCfg({ ...cfg, gemini_camera_ids: [] })}
                  className="btn-secondary py-1"
                >
                  Bỏ chọn
                </button>
              </div>
            </div>

            {cameras.length === 0 ? (
              <div className="text-slate-400 py-3">Chưa có camera nào trong hệ thống.</div>
            ) : (
              <div className="grid grid-cols-2 gap-1.5 max-h-36 overflow-y-auto">
                {cameras.map((c) => {
                  const checked = cfg.gemini_camera_ids.includes(c.id);
                  return (
                    <label
                      key={c.id}
                      className="flex items-center gap-2 p-2 rounded-xl bg-slate-50 dark:bg-slate-800/70 border border-slate-200/70 dark:border-slate-700 cursor-pointer"
                    >
                      <input
                        type="checkbox"
                        checked={checked}
                        onChange={(e) =>
                          setCfg({
                            ...cfg,
                            gemini_camera_ids: e.target.checked
                              ? [...cfg.gemini_camera_ids, c.id]
                              : cfg.gemini_camera_ids.filter((x) => x !== c.id),
                          })
                        }
                        className="accent-blue-600"
                      />
                      <span className="truncate font-medium">{c.name}</span>
                    </label>
                  );
                })}
              </div>
            )}

            <div className="flex items-center justify-between pt-1">
              <label className="flex items-center gap-2 text-slate-700 dark:text-slate-200">
                <input
                  type="checkbox"
                  checked={cfg.gemini_auto_new_cam}
                  onChange={(e) => setCfg({ ...cfg, gemini_auto_new_cam: e.target.checked })}
                  className="accent-blue-600"
                />
                Tự áp dụng Gemini cho camera thêm mới
              </label>
              <button onClick={handleSave} className="btn-primary">
                <Save className="w-3.5 h-3.5" />
                Lưu và áp dụng
              </button>
            </div>
          </div>

          {/* 3. Quotas */}
          <div className="glass-card p-4 space-y-3">
            <h3 className="font-bold text-slate-800 dark:text-slate-100">
              3. Hạn mức & Thông số Phân tích 2 Tầng
            </h3>
            <div>
              <label className="block text-slate-500 mb-1">Chế độ phân tích 2 tầng</label>
              <select
                value={cfg.gemini_tier_mode}
                onChange={(e) => setCfg({ ...cfg, gemini_tier_mode: e.target.value })}
                className="input-base"
              >
                <option value="auto_flash_lite_to_flash">
                  Tự động · Ảnh rồi clip khi cần (Flash-Lite → Flash)
                </option>
                <option value="flash_lite_only">Tiết kiệm · Chỉ Gemini Flash-Lite</option>
                <option value="flash_only">Chuyên sâu · Gemini Flash toàn bộ</option>
              </select>
            </div>
            <div className="grid grid-cols-2 gap-3">
              <div>
                <label className="block text-slate-500 mb-1">Hạn mức hệ thống / ngày</label>
                <input
                  type="number"
                  value={cfg.gemini_daily_limit}
                  onChange={(e) =>
                    setCfg({ ...cfg, gemini_daily_limit: Number(e.target.value) || 300 })
                  }
                  className="input-base"
                />
              </div>
              <div>
                <label className="block text-slate-500 mb-1">Hạn mức mỗi cam / ngày</label>
                <input
                  type="number"
                  value={cfg.gemini_per_cam_limit}
                  onChange={(e) =>
                    setCfg({ ...cfg, gemini_per_cam_limit: Number(e.target.value) || 45 })
                  }
                  className="input-base"
                />
              </div>
              <div>
                <label className="block text-slate-500 mb-1">Luồng xử lý đồng thời</label>
                <input
                  type="number"
                  value={cfg.gemini_concurrency}
                  onChange={(e) =>
                    setCfg({ ...cfg, gemini_concurrency: Number(e.target.value) || 2 })
                  }
                  className="input-base"
                />
              </div>
              <div>
                <label className="block text-slate-500 mb-1">Chống spam Cooldown (giây)</label>
                <input
                  type="number"
                  value={cfg.gemini_cooldown_sec}
                  onChange={(e) =>
                    setCfg({ ...cfg, gemini_cooldown_sec: Number(e.target.value) || 20 })
                  }
                  className="input-base"
                />
              </div>
            </div>
          </div>
        </div>

        {/* Right: Telegram Bot */}
        <div className="lg:col-span-6 space-y-3 text-xs">
          <div className="glass-card p-4 space-y-2">
            <h3 className="font-bold text-slate-800 dark:text-slate-100">
              Hướng dẫn 5 bước kết nối @BotFather & ghép nối /pair
            </h3>
            <ol className="list-decimal list-inside space-y-1 text-slate-600 dark:text-slate-300 leading-relaxed">
              <li>Mở Telegram tìm <strong>@BotFather</strong> → gửi <code>/newbot</code> để tạo bot và sao chép Bot Token.</li>
              <li>Dán Bot Token vào ô bên dưới → nhấn <strong>Xác minh getMe</strong> để kiểm tra và lưu.</li>
              <li>Nhấn <strong>Tạo mã ghép nối</strong> để sinh mã 6 ký tự.</li>
              <li>Mở chat với bot vừa tạo và gửi lệnh <code>/pair &lt;MÃ&gt;</code> hoặc <code>/id</code>.</li>
              <li>Nhấn <strong>Kiểm tra ghép nối</strong> để tự điền Chat ID → nhấn <strong>Gửi tin thử</strong>.</li>
            </ol>
          </div>

          <div className="glass-card p-4 space-y-3">
            <div className="flex items-center justify-between">
              <h3 className="font-bold text-slate-800 dark:text-slate-100">
                Cấu hình Telegram Bot API
              </h3>
              <span className="px-2.5 py-0.5 glass-pill text-[11px] font-semibold">
                {botStatus}
              </span>
            </div>

            <div>
              <label className="block text-slate-500 mb-1">Bot Token</label>
              <input
                type="password"
                value={cfg.telegram_bot_token}
                onChange={(e) => setCfg({ ...cfg, telegram_bot_token: e.target.value })}
                placeholder="123456:ABC..."
                className="input-base font-mono"
              />
            </div>

            <div className="grid grid-cols-2 gap-3">
              <div>
                <label className="block text-slate-500 mb-1">Chat ID chính</label>
                <input
                  value={cfg.telegram_chat_id}
                  onChange={(e) => setCfg({ ...cfg, telegram_chat_id: e.target.value })}
                  placeholder="Tự điền sau /pair hoặc nhập -100..."
                  className="input-base"
                />
              </div>
              <div>
                <label className="block text-slate-500 mb-1">Độ dài clip gửi Telegram</label>
                <select
                  value={cfg.telegram_clip_sec}
                  onChange={(e) =>
                    setCfg({ ...cfg, telegram_clip_sec: Number(e.target.value) || 15 })
                  }
                  className="input-base"
                >
                  <option value={10}>10 giây</option>
                  <option value={15}>15 giây</option>
                  <option value={30}>30 giây</option>
                </select>
              </div>
              <div>
                <label className="block text-slate-500 mb-1">Nhắc lại khẩn cấp (giây, 0=tắt)</label>
                <input
                  type="number"
                  value={cfg.telegram_urgent_repeat_sec}
                  onChange={(e) =>
                    setCfg({ ...cfg, telegram_urgent_repeat_sec: Number(e.target.value) || 0 })
                  }
                  className="input-base"
                />
              </div>
              <div>
                <label className="block text-slate-500 mb-1">Chống spam Cooldown (giây)</label>
                <input
                  type="number"
                  value={cfg.telegram_cooldown_sec}
                  onChange={(e) =>
                    setCfg({ ...cfg, telegram_cooldown_sec: Number(e.target.value) || 20 })
                  }
                  className="input-base"
                />
              </div>
            </div>

            <div className="space-y-1.5 pt-1">
              <label className="flex items-center gap-2">
                <input
                  type="checkbox"
                  checked={cfg.telegram_enabled}
                  onChange={(e) => setCfg({ ...cfg, telegram_enabled: e.target.checked })}
                  className="accent-blue-600"
                />
                Bật Telegram Bot gửi cảnh báo tự động
              </label>
              <label className="flex items-center gap-2">
                <input
                  type="checkbox"
                  checked={cfg.telegram_fallback_text}
                  onChange={(e) => setCfg({ ...cfg, telegram_fallback_text: e.target.checked })}
                  className="accent-blue-600"
                />
                Nhắn văn bản / ảnh dự phòng khi cắt video lỗi
              </label>
              <label className="flex items-center gap-2">
                <input
                  type="checkbox"
                  checked={cfg.telegram_attach_media}
                  onChange={(e) => setCfg({ ...cfg, telegram_attach_media: e.target.checked })}
                  className="accent-blue-600"
                />
                Gửi kèm ảnh chụp / video clip phương tiện
              </label>
              <label className="flex items-center gap-2">
                <input
                  type="checkbox"
                  checked={cfg.quiet_hours_enabled}
                  onChange={(e) => setCfg({ ...cfg, quiet_hours_enabled: e.target.checked })}
                  className="accent-blue-600"
                />
                Quiet Hours: Tắt thông báo thường trong khung giờ yên tĩnh (té ngã vẫn báo)
              </label>
            </div>

            <div className="grid grid-cols-2 gap-3">
              <div>
                <label className="block text-slate-500 mb-1">Bắt đầu Quiet Hours</label>
                <input
                  type="time"
                  value={cfg.quiet_start}
                  onChange={(e) => setCfg({ ...cfg, quiet_start: e.target.value })}
                  className="input-base"
                />
              </div>
              <div>
                <label className="block text-slate-500 mb-1">Kết thúc Quiet Hours</label>
                <input
                  type="time"
                  value={cfg.quiet_end}
                  onChange={(e) => setCfg({ ...cfg, quiet_end: e.target.value })}
                  className="input-base"
                />
              </div>
            </div>

            {pairCode && (
              <div className="p-3 rounded-xl bg-blue-50 dark:bg-blue-950/60 border border-blue-200 dark:border-blue-800 flex items-center justify-between">
                <div>
                  <div className="text-[11px] text-blue-700 dark:text-blue-300">
                    Gửi tin nhắn sau cho Bot của bạn:
                  </div>
                  <div className="font-mono text-sm font-bold text-blue-800 dark:text-blue-200">
                    /pair {pairCode}
                  </div>
                </div>
                <button onClick={handleCheckPair} disabled={busy} className="btn-primary">
                  <RefreshCw className="w-3.5 h-3.5" />
                  Kiểm tra ghép nối
                </button>
              </div>
            )}

            <div className="flex flex-wrap gap-2 pt-2">
              <button onClick={handleVerifyTelegram} disabled={busy} className="btn-primary">
                <CheckCircle2 className="w-3.5 h-3.5" />
                Xác minh getMe
              </button>
              <button onClick={handleGeneratePair} className="btn-secondary">
                Tạo mã ghép nối
              </button>
              <button onClick={handleSendTest} disabled={busy} className="btn-secondary">
                <Send className="w-3.5 h-3.5" />
                Gửi tin thử
              </button>
              <button onClick={handleSave} className="btn-secondary ml-auto">
                <Save className="w-3.5 h-3.5" />
                Lưu cấu hình
              </button>
            </div>
          </div>
        </div>
      </div>

      {/* LocalAlarm Active Deterrence Card */}
      <div className="glass-card p-5 space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div>
            <h3 className="text-sm font-bold text-slate-800 dark:text-slate-100 flex items-center gap-2">
              <BellRing className="w-4 h-4 text-rose-500" />
              Răn đe chủ động (LocalAlarm — Còi PC · Giọng nói tiếng Việt · Spot Monitor · Loa Camera)
            </h3>
            <p className="text-xs text-slate-500 dark:text-slate-400">
              Tự động phản ứng tức thì tại chỗ khi phát hiện xâm nhập, té ngã hoặc cảnh báo khẩn cấp.
            </p>
          </div>
          <label className="flex items-center gap-2 font-bold text-rose-600 dark:text-rose-400 cursor-pointer">
            <input
              type="checkbox"
              checked={Boolean(cfg.local_alarm_enabled)}
              onChange={(e) => setCfg({ ...cfg, local_alarm_enabled: e.target.checked })}
              className="accent-rose-600"
            />
            Bật Răn đe chủ động
          </label>
        </div>

        <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-4 gap-2.5 text-xs">
          <label className="flex items-center gap-2 p-2.5 rounded-xl bg-slate-50 dark:bg-slate-800/70 border border-slate-200/80 dark:border-slate-700 cursor-pointer">
            <input
              type="checkbox"
              checked={cfg.local_alarm_siren !== false}
              onChange={(e) => setCfg({ ...cfg, local_alarm_siren: e.target.checked })}
              className="accent-rose-600"
            />
            <span>Hú còi Siren trên loa PC</span>
          </label>
          <label className="flex items-center gap-2 p-2.5 rounded-xl bg-slate-50 dark:bg-slate-800/70 border border-slate-200/80 dark:border-slate-700 cursor-pointer">
            <input
              type="checkbox"
              checked={cfg.local_alarm_tts !== false}
              onChange={(e) => setCfg({ ...cfg, local_alarm_tts: e.target.checked })}
              className="accent-blue-600"
            />
            <span>Đọc cảnh báo tiếng Việt (TTS)</span>
          </label>
          <label className="flex items-center gap-2 p-2.5 rounded-xl bg-slate-50 dark:bg-slate-800/70 border border-slate-200/80 dark:border-slate-700 cursor-pointer">
            <input
              type="checkbox"
              checked={Boolean(cfg.local_alarm_spot_monitor)}
              onChange={(e) => setCfg({ ...cfg, local_alarm_spot_monitor: e.target.checked })}
              className="accent-blue-600"
            />
            <span>Tự bật cửa sổ Spot Monitor</span>
          </label>
          <label className="flex items-center gap-2 p-2.5 rounded-xl bg-slate-50 dark:bg-slate-800/70 border border-slate-200/80 dark:border-slate-700 cursor-pointer">
            <input
              type="checkbox"
              checked={Boolean(cfg.local_alarm_camera_speaker)}
              onChange={(e) => setCfg({ ...cfg, local_alarm_camera_speaker: e.target.checked })}
              className="accent-amber-600"
            />
            <span>Phát còi ra loa Camera (WebRTC)</span>
          </label>
        </div>

        <div className="flex flex-wrap items-end gap-2">
          <div className="flex-1 min-w-[260px]">
            <label className="block text-slate-500 mb-1">Câu cảnh báo đọc bằng giọng nói tiếng Việt</label>
            <input
              value={cfg.local_alarm_message || ""}
              onChange={(e) => setCfg({ ...cfg, local_alarm_message: e.target.value })}
              className="input-base"
              placeholder="Cảnh báo an ninh! Phát hiện xâm nhập trái phép..."
            />
          </div>
          <button
            onClick={async () => {
              const targetCam = cameras[0];
              const st = await api.getSystemStats().catch(() => null);
              await triggerLocalAlarm(
                {
                  id: "test_alarm",
                  camera_id: targetCam?.id || "",
                  camera_name: targetCam?.name || "Cổng chính",
                  event_type: "person",
                  severity: "critical",
                  confidence: 0.99,
                  summary: "Kiểm thử Răn đe chủ động (LocalAlarm)",
                  gemini_analysis: "",
                  snapshot_path: "",
                  plate_number: "",
                  created_at: new Date().toISOString(),
                  acknowledged: false,
                },
                { ...cfg, local_alarm_enabled: true },
                st?.go2rtc_port
              );
              onNotify("Đang phát thử Răn đe chủ động (LocalAlarm)!");
            }}
            className="btn-primary bg-rose-600 hover:bg-rose-700"
          >
            <BellRing className="w-3.5 h-3.5" />
            Thử kích hoạt Răn đe
          </button>
          <button
            onClick={() => {
              stopLocalAlarm();
              onNotify("Đã tắt còi và giọng đọc cảnh báo");
            }}
            className="btn-secondary"
          >
            <VolumeX className="w-3.5 h-3.5" />
            Tắt còi ngay
          </button>
          <button onClick={handleSave} className="btn-primary">
            <Save className="w-3.5 h-3.5" />
            Lưu Răn đe
          </button>
        </div>
      </div>
    </div>
  );
};
