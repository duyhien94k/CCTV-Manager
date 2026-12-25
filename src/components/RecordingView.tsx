import React, { useEffect, useState } from "react";
import { Disc, HardDrive, Save, Trash2 } from "lucide-react";
import { api } from "../api";
import type { Camera, ScheduleGrid, StorageConfig, SystemStats } from "../types";

interface RecordingViewProps {
  cameras: Camera[];
  stats: SystemStats | null;
  onRefresh: () => void;
  onNotify: (msg: string) => void;
}

const DAYS = ["T2", "T3", "T4", "T5", "T6", "T7", "CN"];

export const RecordingView: React.FC<RecordingViewProps> = ({
  cameras,
  stats,
  onRefresh,
  onNotify,
}) => {
  const [cfg, setCfg] = useState<StorageConfig>({
    storage_path: "",
    retention_days: 14,
    max_storage_gb: 100,
    segment_minutes: 15,
    auto_overwrite: true,
  });
  const [usedBytes, setUsedBytes] = useState(0);
  const [schedCamId, setSchedCamId] = useState("");
  const [schedule, setSchedule] = useState<ScheduleGrid>({
    camera_id: "",
    enabled: false,
    matrix: Array.from({ length: 7 }, () => Array(24).fill(0)),
  });

  useEffect(() => {
    api.getStorageConfig().then(setCfg).catch(() => {});
    api.getStorageUsedBytes().then(setUsedBytes).catch(() => {});
  }, []);

  useEffect(() => {
    if (!schedCamId && cameras.length > 0) {
      setSchedCamId(cameras[0].id);
    }
  }, [cameras, schedCamId]);

  useEffect(() => {
    if (!schedCamId) return;
    api.getSchedule(schedCamId).then(setSchedule).catch(() => {});
  }, [schedCamId]);

  const handleSaveCfg = async () => {
    await api.saveStorageConfig(cfg);
    onNotify("Đã lưu cấu hình ổ đĩa & chính sách Smart Storage");
  };

  const handleCleanup = async () => {
    try {
      const freed = await api.cleanupStorageNow();
      const nowUsed = await api.getStorageUsedBytes();
      setUsedBytes(nowUsed);
      onNotify(`Smart Storage đã dọn ${(freed / 1024 / 1024).toFixed(1)} MB tệp cũ`);
    } catch (e) {
      onNotify(String(e));
    }
  };

  const handleCameraRecMode = async (camId: string, mode: string) => {
    try {
      const msg = await api.setCameraRecording(camId, mode);
      onRefresh();
      onNotify(msg);
    } catch (e) {
      onNotify(`Lỗi ghi hình: ${e}`);
    }
  };

  const toggleCell = (d: number, h: number) => {
    setSchedule((prev) => {
      const next = prev.matrix.map((row) => [...row]);
      next[d][h] = (next[d][h] + 1) % 4;
      return { ...prev, matrix: next };
    });
  };

  const applyPreset = (preset: "day_motion" | "all_24x7" | "night_ai" | "off") => {
    const matrix = Array.from({ length: 7 }, (_, d) =>
      Array.from({ length: 24 }, (_, h) => {
        if (preset === "off") return 0;
        if (preset === "all_24x7") return 1;
        if (preset === "day_motion") return h >= 6 && h < 20 ? 2 : 1;
        // night_ai
        return d >= 5 || h < 7 || h >= 19 ? 3 : 2;
      })
    );
    setSchedule((prev) => ({ ...prev, enabled: preset !== "off", matrix }));
  };

  const usedGb = usedBytes / 1024 / 1024 / 1024;
  const pct = Math.min(100, (usedGb / Math.max(1, cfg.max_storage_gb)) * 100);

  return (
    <div className="h-full flex flex-col gap-3 p-4 overflow-y-auto">
      {/* Header */}
      <div className="glass-card p-4 flex flex-wrap items-center justify-between gap-2">
        <div>
          <h2 className="text-sm font-bold text-slate-800 dark:text-slate-100">
            Ghi hình & Quản lý Lưu trữ
          </h2>
          <p className="text-xs text-slate-500 dark:text-slate-400">
            Cấu hình chế độ ghi fMP4 chống mất điện cho từng kênh (24/7, chuyển động, AI), ổ đĩa và Smart Storage.
          </p>
        </div>
        <div className="flex items-center gap-2">
          <button onClick={handleCleanup} className="btn-secondary">
            <Trash2 className="w-3.5 h-3.5" />
            Dọn kho lưu trữ
          </button>
          <button onClick={handleSaveCfg} className="btn-primary">
            <Save className="w-3.5 h-3.5" />
            Lưu cấu hình ổ đĩa
          </button>
        </div>
      </div>

      {/* Config + Disk Monitor */}
      <div className="grid grid-cols-1 lg:grid-cols-12 gap-3">
        <div className="lg:col-span-7 glass-card p-4 space-y-3 text-xs">
          <h3 className="font-bold text-slate-800 dark:text-slate-100">
            Cấu hình ổ cứng & Chính sách lưu trữ
          </h3>
          <div>
            <label className="block text-slate-500 font-medium mb-1">
              Đường dẫn thư mục lưu trữ (để trống dùng AppData mặc định)
            </label>
            <input
              value={cfg.storage_path}
              onChange={(e) => setCfg({ ...cfg, storage_path: e.target.value })}
              placeholder="VD: D:\CameraRecordings"
              className="input-base"
            />
          </div>
          <div className="grid grid-cols-2 gap-3">
            <div>
              <label className="block text-slate-500 font-medium mb-1">Số ngày lưu giữ</label>
              <input
                type="number"
                min={1}
                max={365}
                value={cfg.retention_days}
                onChange={(e) => setCfg({ ...cfg, retention_days: Number(e.target.value) || 14 })}
                className="input-base"
              />
            </div>
            <div>
              <label className="block text-slate-500 font-medium mb-1">
                Giới hạn dung lượng (GB)
              </label>
              <input
                type="number"
                min={5}
                value={cfg.max_storage_gb}
                onChange={(e) => setCfg({ ...cfg, max_storage_gb: Number(e.target.value) || 100 })}
                className="input-base"
              />
            </div>
            <div>
              <label className="block text-slate-500 font-medium mb-1">
                Độ dài mỗi đoạn fMP4 (phút)
              </label>
              <input
                type="number"
                min={1}
                max={60}
                value={cfg.segment_minutes}
                onChange={(e) => setCfg({ ...cfg, segment_minutes: Number(e.target.value) || 15 })}
                className="input-base"
              />
            </div>
            <label className="flex items-center gap-2 self-end pb-2 font-medium text-slate-700 dark:text-slate-200">
              <input
                type="checkbox"
                checked={cfg.auto_overwrite}
                onChange={(e) => setCfg({ ...cfg, auto_overwrite: e.target.checked })}
                className="accent-blue-600"
              />
              Tự động ghi đè tệp cũ khi ổ đầy
            </label>
          </div>
        </div>

        <div className="lg:col-span-5 glass-card p-4 space-y-3 text-xs">
          <h3 className="font-bold text-slate-800 dark:text-slate-100 flex items-center gap-1.5">
            <HardDrive className="w-4 h-4 text-blue-600" />
            Tình trạng Dung lượng Đĩa & Kho lưu trữ
          </h3>
          <div className="space-y-2">
            {(stats?.drives ?? []).map((d) => (
              <div
                key={d.mount}
                className="p-2.5 rounded-xl bg-slate-50 dark:bg-slate-800/70 border border-slate-200/70 dark:border-slate-700 flex items-center justify-between"
              >
                <span className="font-bold text-slate-800 dark:text-slate-100">{d.mount}</span>
                <span className="text-slate-600 dark:text-slate-300">
                  Trống <strong>{d.free_gb.toFixed(1)} GB</strong> / Tổng {d.total_gb.toFixed(1)} GB
                </span>
              </div>
            ))}
          </div>

          <div className="pt-2">
            <div className="flex justify-between text-[11px] mb-1">
              <span className="text-slate-500">Dung lượng kho video đã sử dụng</span>
              <span className="font-bold text-slate-800 dark:text-slate-100">
                {usedGb.toFixed(2)} GB / {cfg.max_storage_gb} GB ({pct.toFixed(1)}%)
              </span>
            </div>
            <div className="h-2 rounded-full bg-slate-200 dark:bg-slate-700 overflow-hidden">
              <div
                className="h-full bg-blue-600 rounded-full transition-all"
                style={{ width: `${pct}%` }}
              />
            </div>
          </div>
        </div>
      </div>

      {/* Per-camera Recording Modes */}
      <div className="glass-card p-4 space-y-3">
        <h3 className="text-xs font-bold text-slate-800 dark:text-slate-100">
          Chế độ ghi hình theo từng camera
        </h3>
        {cameras.length === 0 ? (
          <div className="text-center text-xs text-slate-400 py-6">
            Chưa có camera nào để cấu hình ghi hình.
          </div>
        ) : (
          <div className="grid grid-cols-1 md:grid-cols-2 xl:grid-cols-3 gap-2.5">
            {cameras.map((cam) => (
              <div
                key={cam.id}
                className="p-3 rounded-xl bg-slate-50 dark:bg-slate-800/70 border border-slate-200/80 dark:border-slate-700 flex items-center justify-between gap-2 text-xs"
              >
                <div className="min-w-0">
                  <div className="font-bold text-slate-800 dark:text-slate-100 truncate flex items-center gap-1.5">
                    <Disc
                      className={`w-3.5 h-3.5 ${
                        cam.recording_mode !== "off"
                          ? "text-rose-500 animate-pulse"
                          : "text-slate-400"
                      }`}
                    />
                    {cam.name}
                  </div>
                  <div className="text-[10px] text-slate-400 pl-5">{cam.ip}</div>
                </div>
                <select
                  value={cam.recording_mode}
                  onChange={(e) => handleCameraRecMode(cam.id, e.target.value)}
                  className="input-base w-auto py-1 text-[11px]"
                >
                  <option value="off">Tắt</option>
                  <option value="24x7">Ghi 24/7</option>
                  <option value="motion">Chuyển động</option>
                  <option value="ai">Sự kiện AI</option>
                </select>
              </div>
            ))}
          </div>
        )}
      </div>

      {/* 7x24 Schedule Grid */}
      <div className="glass-card p-4 space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex flex-wrap items-center gap-2.5 text-xs">
            <h3 className="font-bold text-slate-800 dark:text-slate-100">
              Lịch biểu Ghi hình & AI 7×24 giờ
            </h3>
            <select
              value={schedCamId}
              onChange={(e) => setSchedCamId(e.target.value)}
              className="input-base w-44 py-1"
            >
              {cameras.length === 0 && <option value="">-- Chưa có camera --</option>}
              {cameras.map((c) => (
                <option key={c.id} value={c.id}>
                  {c.name}
                </option>
              ))}
            </select>
            <label className="flex items-center gap-1.5 font-medium text-slate-700 dark:text-slate-200">
              <input
                type="checkbox"
                checked={schedule.enabled}
                onChange={(e) => setSchedule({ ...schedule, enabled: e.target.checked })}
                className="accent-blue-600"
              />
              Bật lịch 7×24 cho cam
            </label>
          </div>

          <div className="flex flex-wrap items-center gap-1.5">
            <button onClick={() => applyPreset("day_motion")} className="btn-secondary py-1">
              Ngày Motion · Đêm 24/7
            </button>
            <button onClick={() => applyPreset("all_24x7")} className="btn-secondary py-1">
              24/7 Cả tuần
            </button>
            <button onClick={() => applyPreset("night_ai")} className="btn-secondary py-1">
              Giờ nghỉ bật AI
            </button>
            <button onClick={() => applyPreset("off")} className="btn-secondary py-1">
              Tắt hết
            </button>
            <button
              onClick={async () => {
                if (!schedCamId) return;
                await api.saveSchedule({ ...schedule, camera_id: schedCamId });
                onNotify("Đã lưu lịch biểu 7×24 giờ");
              }}
              className="btn-primary py-1"
            >
              Lưu lịch 7×24
            </button>
          </div>
        </div>

        <p className="text-[11px] text-slate-500">
          Bấm vào từng ô giờ để đổi chế độ: Tắt (xám) → 24/7 (xanh dương) → Motion (vàng) → AI (đỏ).
        </p>

        <div className="overflow-x-auto">
          <div className="min-w-[680px] space-y-1">
            <div className="grid grid-cols-[40px_repeat(24,1fr)] gap-1 text-[10px] text-slate-400 text-center">
              <div />
              {Array.from({ length: 24 }, (_, h) => (
                <div key={h}>{String(h).padStart(2, "0")}</div>
              ))}
            </div>
            {DAYS.map((day, dIdx) => (
              <div key={day} className="grid grid-cols-[40px_repeat(24,1fr)] gap-1 items-center">
                <span className="text-[11px] font-bold text-slate-600 dark:text-slate-300">
                  {day}
                </span>
                {Array.from({ length: 24 }, (_, hIdx) => {
                  const val = schedule.matrix[dIdx]?.[hIdx] ?? 0;
                  const cls =
                    val === 1
                      ? "bg-blue-500"
                      : val === 2
                      ? "bg-amber-400"
                      : val === 3
                      ? "bg-rose-500"
                      : "bg-slate-200 dark:bg-slate-700";
                  return (
                    <button
                      key={hIdx}
                      onClick={() => toggleCell(dIdx, hIdx)}
                      className={`h-5 rounded ${cls} hover:opacity-80 transition`}
                    />
                  );
                })}
              </div>
            ))}
          </div>
        </div>
      </div>
    </div>
  );
};
