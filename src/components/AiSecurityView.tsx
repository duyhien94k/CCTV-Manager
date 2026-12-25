import React, { useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { Cpu, Download, FolderOpen, RefreshCw, Save, Sparkles, Trash2, Undo2 } from "lucide-react";
import { api, isTauri } from "../api";
import type {
  Camera,
  CameraAiConfig,
  LocalAiBox,
  LocalAiPluginStatus,
  RoiPoint,
  RoiShape,
} from "../types";

interface AiSecurityViewProps {
  cameras: Camera[];
  globalAiEnabled: boolean;
  onToggleGlobalAi: (v: boolean) => void;
  onRefresh: () => void;
  onNotify: (msg: string) => void;
}

const DEFAULT_AI: CameraAiConfig = {
  camera_id: "",
  enabled: false,
  detect_person: true,
  detect_vehicle: false,
  yolox_confidence: 55,
  loitering_sec: 20,
  max_fps: 2,
  motion_sensitivity: 55,
  detect_fall: false,
  fall_angle_sensitivity: 60,
  fall_confirm_sec: 4,
  detect_fire_smoke: false,
  fire_sensitivity: 60,
  model_profile: "yolox-nano",
  sahi_enabled: false,
  ppe_enabled: false,
  face_enabled: false,
  shapes: [],
};

export const AiSecurityView: React.FC<AiSecurityViewProps> = ({
  cameras,
  globalAiEnabled,
  onToggleGlobalAi,
  onRefresh,
  onNotify,
}) => {
  const [search, setSearch] = useState("");
  const [selectedCamId, setSelectedCamId] = useState<string>("");
  const [cfg, setCfg] = useState<CameraAiConfig>(DEFAULT_AI);
  const [drawMode, setDrawMode] = useState<"polygon" | "tripwire" | "privacy">("polygon");
  const [draftPoints, setDraftPoints] = useState<RoiPoint[]>([]);
  const [frameUrl, setFrameUrl] = useState<string>("");
  const [testResult, setTestResult] = useState<string>("Chưa chạy suy luận thử trên khung hình hiện tại.");
  const [runningTest, setRunningTest] = useState(false);
  const [aiPlugin, setAiPlugin] = useState<LocalAiPluginStatus | null>(null);
  const [installingPlugin, setInstallingPlugin] = useState(false);
  const [installProgress, setInstallProgress] = useState<{ percent: number; message: string } | null>(null);
  const [detectedBoxes, setDetectedBoxes] = useState<LocalAiBox[]>([]);

  const canvasRef = useRef<HTMLCanvasElement | null>(null);

  const loadPluginStatus = () => {
    api
      .getLocalAiPluginStatus()
      .then(setAiPlugin)
      .catch(() => {});
  };

  useEffect(() => {
    loadPluginStatus();
    if (!isTauri()) return;
    let unlisten: (() => void) | null = null;
    listen<{ percent: number; message: string }>("ai-plugin-progress", (ev) => {
      setInstallProgress(ev.payload);
    }).then((u) => {
      unlisten = u;
    });
    return () => {
      if (unlisten) unlisten();
    };
  }, []);

  useEffect(() => {
    if (!selectedCamId && cameras.length > 0) {
      setSelectedCamId(cameras[0].id);
    }
  }, [cameras, selectedCamId]);

  useEffect(() => {
    if (!selectedCamId) return;
    api
      .getCameraAiConfig(selectedCamId)
      .then((c) => setCfg({ ...DEFAULT_AI, ...c, camera_id: selectedCamId }))
      .catch(() => setCfg({ ...DEFAULT_AI, camera_id: selectedCamId }));
    setDraftPoints([]);
    setFrameUrl("");
  }, [selectedCamId]);

  const selectedCam = cameras.find((c) => c.id === selectedCamId) || null;
  const aiActiveCount = cameras.filter((c) => c.ai_enabled).length;

  // Render ROI shapes + draft points onto Canvas
  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    const W = canvas.width;
    const H = canvas.height;
    ctx.clearRect(0, 0, W, H);

    // Subtle grid backdrop when no frame
    if (!frameUrl) {
      ctx.fillStyle = "#0f172a";
      ctx.fillRect(0, 0, W, H);
      ctx.strokeStyle = "rgba(148,163,184,0.12)";
      for (let x = 0; x < W; x += 40) {
        ctx.beginPath();
        ctx.moveTo(x, 0);
        ctx.lineTo(x, H);
        ctx.stroke();
      }
      for (let y = 0; y < H; y += 40) {
        ctx.beginPath();
        ctx.moveTo(0, y);
        ctx.lineTo(W, y);
        ctx.stroke();
      }
    }

    const drawShape = (kind: string, pts: RoiPoint[], closed: boolean) => {
      if (pts.length === 0) return;
      ctx.save();
      ctx.lineWidth = 2.5;
      if (kind === "polygon") {
        ctx.strokeStyle = "#3b82f6";
        ctx.fillStyle = "rgba(59,130,246,0.22)";
      } else if (kind === "tripwire") {
        ctx.strokeStyle = "#f43f5e";
        ctx.fillStyle = "transparent";
      } else {
        ctx.strokeStyle = "#94a3b8";
        ctx.fillStyle = "rgba(15,23,42,0.78)";
      }

      ctx.beginPath();
      pts.forEach((p, idx) => {
        const px = p.x * W;
        const py = p.y * H;
        if (idx === 0) ctx.moveTo(px, py);
        else ctx.lineTo(px, py);
      });
      if (closed && kind !== "tripwire") {
        ctx.closePath();
        ctx.fill();
      }
      ctx.stroke();

      pts.forEach((p) => {
        ctx.beginPath();
        ctx.arc(p.x * W, p.y * H, 4.5, 0, Math.PI * 2);
        ctx.fillStyle = "#ffffff";
        ctx.fill();
        ctx.stroke();
      });
      ctx.restore();
    };

    cfg.shapes.forEach((s) => drawShape(s.kind, s.points, true));
    drawShape(drawMode, draftPoints, false);

    // Draw Local AI detection boxes when present
    detectedBoxes.forEach((b) => {
      const bx = b.x * W;
      const by = b.y * H;
      const bw = b.w * W;
      const bh = b.h * H;
      ctx.save();
      ctx.lineWidth = 2.5;
      ctx.strokeStyle = b.label === "person" ? "#10b981" : "#f59e0b";
      ctx.strokeRect(bx, by, bw, bh);
      const tag = `${b.label} ${Math.round(b.confidence * 100)}%`;
      ctx.font = "bold 12px Segoe UI, sans-serif";
      const tw = ctx.measureText(tag).width + 10;
      ctx.fillStyle = b.label === "person" ? "#10b981" : "#f59e0b";
      ctx.fillRect(bx, Math.max(0, by - 18), tw, 18);
      ctx.fillStyle = "#ffffff";
      ctx.fillText(tag, bx + 5, Math.max(13, by - 5));
      ctx.restore();
    });
  }, [cfg.shapes, draftPoints, drawMode, frameUrl, detectedBoxes]);

  const handleCanvasClick = (e: React.MouseEvent<HTMLCanvasElement>) => {
    const rect = e.currentTarget.getBoundingClientRect();
    const x = (e.clientX - rect.left) / rect.width;
    const y = (e.clientY - rect.top) / rect.height;
    const next = [...draftPoints, { x, y }];
    if (drawMode === "tripwire" && next.length === 2) {
      const shape: RoiShape = {
        id: `roi_${Date.now()}`,
        kind: "tripwire",
        label: `Tripwire ${cfg.shapes.length + 1}`,
        points: next,
      };
      setCfg((prev) => ({ ...prev, shapes: [...prev.shapes, shape] }));
      setDraftPoints([]);
    } else {
      setDraftPoints(next);
    }
  };

  const handleCloseShape = () => {
    if (draftPoints.length < 3) {
      onNotify("Cần ít nhất 3 đỉnh để khép vùng Polygon/Privacy");
      return;
    }
    const shape: RoiShape = {
      id: `roi_${Date.now()}`,
      kind: drawMode,
      label: `${drawMode === "polygon" ? "ROI" : "Privacy"} ${cfg.shapes.length + 1}`,
      points: draftPoints,
    };
    setCfg((prev) => ({ ...prev, shapes: [...prev.shapes, shape] }));
    setDraftPoints([]);
  };

  const handleRefreshFrame = async () => {
    if (!selectedCam) return;
    try {
      const snap = await api.captureCameraSnapshot(selectedCam.id, true);
      setFrameUrl(snap);
      onNotify(`Đã chụp khung hình trực tiếp từ ${selectedCam.name}`);
    } catch (e) {
      onNotify(`Không lấy được khung hình: ${e}`);
    }
  };

  const handleInstallPlugin = async () => {
    setInstallingPlugin(true);
    setInstallProgress({ percent: 5, message: "Đang kết nối tải Plugin AI Cục bộ..." });
    try {
      const st = await api.installLocalAiPlugin();
      setAiPlugin(st);
      onNotify("Đã tải và cài đặt Plugin AI Cục bộ (YOLOX Nano + MediaPipe Pose)!");
    } catch (e) {
      onNotify(`Lỗi cài Plugin AI: ${String(e)}`);
    } finally {
      setInstallingPlugin(false);
    }
  };

  const handleUninstallPlugin = async () => {
    try {
      const st = await api.uninstallLocalAiPlugin();
      setAiPlugin(st);
      setDetectedBoxes([]);
      onNotify("Đã gỡ bỏ Plugin AI Cục bộ để giải phóng dung lượng");
    } catch (e) {
      onNotify(String(e));
    }
  };

  const handleTestAi = async () => {
    if (!selectedCam) {
      onNotify("Hãy chọn camera trước");
      return;
    }
    setRunningTest(true);
    setDetectedBoxes([]);
    try {
      const t0 = performance.now();
      let snap = frameUrl;
      if (!snap) {
        try {
          snap = await api.captureCameraSnapshot(selectedCam.id, true);
          setFrameUrl(snap);
        } catch {
          snap = "";
        }
      }

      if (aiPlugin?.installed) {
        const res = await api.runLocalAiInference(selectedCam.id, cfg.yolox_confidence / 100);
        setDetectedBoxes(res.boxes || []);
        const summary = `${res.summary} (${res.elapsed_ms}ms · ${cfg.shapes.length} ROI)`;
        setTestResult(summary);
        if (res.ok) {
          await api.recordSecurityEvent({
            id: "",
            camera_id: selectedCam.id,
            camera_name: selectedCam.name,
            event_type: res.fall_detected ? "fall" : res.boxes.some((b) => b.label !== "person") ? "vehicle" : "person",
            severity: res.fall_detected ? "critical" : "warning",
            confidence: cfg.yolox_confidence / 100,
            summary,
            gemini_analysis: "",
            snapshot_path: snap,
            plate_number: "",
            created_at: "",
            acknowledged: false,
          });
          onNotify("Đã chạy suy luận Plugin AI Cục bộ và lưu sự kiện!");
        } else {
          onNotify(res.summary);
        }
      } else {
        const elapsed = Math.round(performance.now() - t0);
        const summary = `Kiểm thử cấu hình AI (${cfg.model_profile}) trên ${selectedCam.name}: ${cfg.shapes.length} vùng ROI · Ngưỡng ${cfg.yolox_confidence}% · ${elapsed}ms (Chưa cài Plugin AI Cục bộ)`;
        setTestResult(summary);
        await api.recordSecurityEvent({
          id: "",
          camera_id: selectedCam.id,
          camera_name: selectedCam.name,
          event_type: cfg.detect_fall ? "fall" : "person",
          severity: "info",
          confidence: cfg.yolox_confidence / 100,
          summary,
          gemini_analysis: "",
          snapshot_path: snap,
          plate_number: "",
          created_at: "",
          acknowledged: false,
        });
        onNotify("Đã lưu kiểm thử cấu hình AI (cài thêm Plugin AI Cục bộ để chạy ONNX trực tiếp)");
      }
    } catch (e) {
      setTestResult(String(e));
    } finally {
      setRunningTest(false);
    }
  };

  const handleSave = async () => {
    if (!selectedCamId) return;
    await api.saveCameraAiConfig({ ...cfg, camera_id: selectedCamId });
    onRefresh();
    onNotify("Đã lưu cấu hình AI & vùng ROI");
  };

  const filteredCams = cameras.filter(
    (c) =>
      c.name.toLowerCase().includes(search.toLowerCase()) ||
      c.ip.toLowerCase().includes(search.toLowerCase())
  );

  return (
    <div className="h-full flex flex-col gap-3 p-4 overflow-y-auto">
      {/* Header */}
      <div className="glass-card p-4 flex flex-wrap items-center justify-between gap-2">
        <div>
          <h2 className="text-sm font-bold text-slate-800 dark:text-slate-100">
            AI An ninh (YOLOX · Pose Estimation · ROI)
          </h2>
          <p className="text-xs text-slate-500 dark:text-slate-400">
            Pipeline 3 tầng ONNX: lọc chuyển động trong ROI, nhận diện Người YOLOX, đánh giá Té ngã MediaPipe Pose và vẽ vùng cấm / vạch vượt rào.
          </p>
        </div>
        <div className="flex items-center gap-2">
          <button onClick={onRefresh} className="btn-secondary">
            <RefreshCw className="w-3.5 h-3.5" />
            Làm mới
          </button>
          <button onClick={handleSave} disabled={!selectedCamId} className="btn-primary">
            <Save className="w-3.5 h-3.5" />
            Lưu cấu hình AI
          </button>
        </div>
      </div>

      {/* Optional Local AI Plugin Card (Opt-in Installer Component) */}
      <div className="glass-card p-4 space-y-2.5 text-xs">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <Cpu className="w-4 h-4 text-blue-600" />
            <div>
              <div className="font-bold text-slate-800 dark:text-slate-100">
                Plugin AI Cục bộ (Tùy chọn tách rời — YOLOX Nano DirectML + MediaPipe Pose 33 khớp)
              </div>
              <div className="text-[11px] text-slate-500 dark:text-slate-400">
                {aiPlugin?.installed
                  ? `Đã cài đặt · ${aiPlugin.provider} · YOLOX (${aiPlugin.yolox_size_mb.toFixed(1)} MB) · Pose (${aiPlugin.pose_size_mb.toFixed(1)} MB)`
                  : "Chưa cài đặt — được tách riêng thành Plugin tùy chọn trong bộ cài Windows (chỉ tải về khi khách hàng tích chọn đồng ý)."}
              </div>
            </div>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            <span
              className={`px-2.5 py-1 rounded-full text-[11px] font-bold ${
                aiPlugin?.installed
                  ? "bg-emerald-50 dark:bg-emerald-950/60 text-emerald-700 dark:text-emerald-300 border border-emerald-200 dark:border-emerald-800"
                  : "bg-amber-50 dark:bg-amber-950/60 text-amber-700 dark:text-amber-300 border border-amber-200 dark:border-amber-800"
              }`}
            >
              {aiPlugin?.installed ? "Plugin Sẵn sàng" : "Chưa cài Plugin"}
            </span>
            {!aiPlugin?.installed ? (
              <button
                onClick={handleInstallPlugin}
                disabled={installingPlugin}
                className="btn-primary py-1.5"
              >
                <Download className="w-3.5 h-3.5" />
                {installingPlugin ? "Đang tải Plugin..." : "Tải & Cài đặt Plugin AI Cục bộ"}
              </button>
            ) : (
              <>
                <button
                  onClick={() => api.openLocalAiPluginFolder().catch(() => {})}
                  className="btn-secondary py-1.5"
                >
                  <FolderOpen className="w-3.5 h-3.5" />
                  Thư mục Plugin
                </button>
                <button onClick={handleUninstallPlugin} className="btn-danger py-1.5">
                  <Trash2 className="w-3.5 h-3.5" />
                  Gỡ Plugin
                </button>
              </>
            )}
          </div>
        </div>

        {installingPlugin && installProgress && (
          <div className="space-y-1">
            <div className="flex justify-between text-[11px] text-blue-600 dark:text-blue-300 font-semibold">
              <span>{installProgress.message}</span>
              <span>{installProgress.percent}%</span>
            </div>
            <div className="w-full h-2 rounded-full bg-slate-200 dark:bg-slate-800 overflow-hidden">
              <div
                className="h-full bg-blue-600 transition-all duration-300"
                style={{ width: `${installProgress.percent}%` }}
              />
            </div>
          </div>
        )}

        {detectedBoxes.length > 0 && (
          <div className="flex flex-wrap gap-1.5 pt-1">
            {detectedBoxes.map((b, idx) => (
              <span
                key={idx}
                className="px-2 py-0.5 rounded-full bg-emerald-50 dark:bg-emerald-950/60 text-emerald-700 dark:text-emerald-300 font-mono text-[10px] font-bold"
              >
                {b.label} {Math.round(b.confidence * 100)}%
              </span>
            ))}
          </div>
        )}
      </div>

      {/* Status Bar */}
      <div className="glass-card px-4 py-2.5 flex flex-wrap items-center justify-between gap-2 text-xs">
        <div className="flex flex-wrap items-center gap-2">
          <span className="px-2.5 py-1 rounded-full bg-blue-50 dark:bg-blue-950/60 text-blue-700 dark:text-blue-300 font-semibold">
            Provider: {globalAiEnabled ? (aiPlugin?.installed ? aiPlugin.provider : "Gemini Cloud / Chờ Plugin AI Cục bộ") : "Đang tạm dừng"}
          </span>
          <span className="px-2.5 py-1 glass-pill font-medium">
            {aiActiveCount} / {cameras.length} camera bật AI
          </span>
        </div>
        <label className="flex items-center gap-2 font-bold text-slate-700 dark:text-slate-200 cursor-pointer">
          <input
            type="checkbox"
            checked={globalAiEnabled}
            onChange={(e) => onToggleGlobalAi(e.target.checked)}
            className="accent-blue-600"
          />
          Bật AI toàn hệ thống
        </label>
      </div>

      {/* Main Split */}
      <div className="grid grid-cols-1 lg:grid-cols-12 gap-3 flex-1">
        {/* Camera Selector */}
        <div className="lg:col-span-3 glass-card p-3.5 flex flex-col gap-2.5">
          <h3 className="text-xs font-bold text-slate-800 dark:text-slate-100">
            Danh sách Camera
          </h3>
          <input
            value={search}
            onChange={(e) => setSearch(e.target.value)}
            placeholder="Tìm camera theo tên/IP..."
            className="input-base"
          />
          <div className="space-y-1.5 overflow-y-auto max-h-[520px]">
            {filteredCams.length === 0 ? (
              <div className="text-xs text-slate-400 text-center py-8">
                Không có camera khớp bộ lọc AI.
              </div>
            ) : (
              filteredCams.map((c) => (
                <button
                  key={c.id}
                  onClick={() => setSelectedCamId(c.id)}
                  className={`w-full text-left p-2.5 rounded-xl border text-xs transition ${
                    selectedCamId === c.id
                      ? "bg-blue-50 dark:bg-blue-950/50 border-blue-400"
                      : "bg-slate-50 dark:bg-slate-800/60 border-slate-200 dark:border-slate-700"
                  }`}
                >
                  <div className="flex justify-between items-center">
                    <span className="font-bold text-slate-800 dark:text-slate-100 truncate">
                      {c.name}
                    </span>
                    {c.ai_enabled && (
                      <span className="px-1.5 py-0.5 rounded bg-blue-600 text-white text-[9px] font-bold">
                        AI
                      </span>
                    )}
                  </div>
                  <div className="text-[10px] text-slate-400">{c.ip}</div>
                </button>
              ))
            )}
          </div>
        </div>

        {/* Right: ROI Canvas + Model Controls */}
        <div className="lg:col-span-9 glass-card p-4 space-y-4">
          {/* ROI Toolbar */}
          <div className="flex flex-wrap items-center gap-2">
            {(
              [
                ["polygon", "Vùng cấm (Polygon)"],
                ["tripwire", "Vạch vượt rào (Tripwire)"],
                ["privacy", "Vùng che riêng tư (Privacy)"],
              ] as const
            ).map(([k, lbl]) => (
              <button
                key={k}
                onClick={() => {
                  setDrawMode(k);
                  setDraftPoints([]);
                }}
                className={drawMode === k ? "btn-primary" : "btn-secondary"}
              >
                {lbl}
              </button>
            ))}
          </div>

          <div className="flex flex-wrap items-center gap-2">
            <button onClick={handleRefreshFrame} className="btn-secondary">
              <RefreshCw className="w-3.5 h-3.5" />
              Làm mới khung hình
            </button>
            <button
              onClick={() => setDraftPoints((p) => p.slice(0, -1))}
              className="btn-secondary"
            >
              <Undo2 className="w-3.5 h-3.5" />
              Hoàn tác
            </button>
            <button onClick={handleCloseShape} className="btn-primary">
              Đóng vùng
            </button>
            <button
              onClick={() => {
                setCfg((prev) => ({ ...prev, shapes: [] }));
                setDraftPoints([]);
              }}
              className="btn-danger"
            >
              Xóa vùng
            </button>
            <button
              onClick={handleTestAi}
              disabled={runningTest || !selectedCam}
              className="btn-secondary border-blue-300 text-blue-700 dark:text-blue-300"
            >
              <Sparkles className="w-3.5 h-3.5" />
              {runningTest ? "Đang chạy thử..." : "Chạy thử AI trên khung hình này"}
            </button>
          </div>

          <div className="text-xs text-blue-600 dark:text-blue-400 font-semibold flex justify-between">
            <span>
              Chế độ vẽ {drawMode.toUpperCase()} đang BẬT · Nhấp trái lên khung hình để đặt đỉnh, nhấn Đóng vùng để lưu.
            </span>
            <span className="text-slate-400">
              Camera: {selectedCam ? selectedCam.name : "—"}
            </span>
          </div>

          {/* Interactive ROI Canvas */}
          <div className="relative rounded-xl overflow-hidden border border-slate-200 dark:border-slate-700 bg-slate-950 aspect-[16/7]">
            {frameUrl && (
              <img
                src={frameUrl}
                alt="AI frame"
                className="absolute inset-0 w-full h-full object-contain pointer-events-none"
              />
            )}
            <canvas
              ref={canvasRef}
              width={960}
              height={420}
              onClick={handleCanvasClick}
              className="relative w-full h-full cursor-crosshair"
            />
          </div>

          <div className="text-xs text-slate-600 dark:text-slate-300 bg-slate-50 dark:bg-slate-800/70 px-3 py-2 rounded-xl border border-slate-200/70 dark:border-slate-700">
            {testResult}
          </div>

          {/* Two-column AI Parameters */}
          <div className="grid grid-cols-1 md:grid-cols-2 gap-4 text-xs">
            {/* YOLOX & Motion */}
            <div className="p-4 rounded-2xl bg-slate-50/90 dark:bg-slate-800/60 border border-slate-200/80 dark:border-slate-700 space-y-3">
              <div className="flex items-center justify-between">
                <h4 className="font-bold text-slate-800 dark:text-slate-100">
                  1. Mô hình YOLOX & Chuyển động
                </h4>
                <label className="flex items-center gap-1.5 font-semibold text-blue-600">
                  <input
                    type="checkbox"
                    checked={cfg.enabled}
                    onChange={(e) => setCfg({ ...cfg, enabled: e.target.checked })}
                    className="accent-blue-600"
                  />
                  Bật AI cho camera này
                </label>
              </div>
              <label className="flex items-center gap-2">
                <input
                  type="checkbox"
                  checked={cfg.detect_person}
                  onChange={(e) => setCfg({ ...cfg, detect_person: e.target.checked })}
                  className="accent-blue-600"
                />
                Bật nhận diện Người (YOLOX ONNX)
              </label>
              <label className="flex items-center gap-2">
                <input
                  type="checkbox"
                  checked={cfg.detect_vehicle}
                  onChange={(e) => setCfg({ ...cfg, detect_vehicle: e.target.checked })}
                  className="accent-blue-600"
                />
                Bật nhận diện Phương tiện (Ô tô, Xe máy, Xe tải)
              </label>

              <div>
                <div className="flex justify-between mb-1 font-medium">
                  <span>Độ tin cậy YOLOX ({cfg.yolox_confidence}%)</span>
                </div>
                <input
                  type="range"
                  min={20}
                  max={95}
                  value={cfg.yolox_confidence}
                  onChange={(e) => setCfg({ ...cfg, yolox_confidence: Number(e.target.value) })}
                  className="w-full accent-blue-600"
                />
              </div>

              <div className="grid grid-cols-2 gap-3">
                <div>
                  <label className="block mb-1 font-medium">Lảng vảng ROI (giây)</label>
                  <input
                    type="number"
                    value={cfg.loitering_sec}
                    onChange={(e) => setCfg({ ...cfg, loitering_sec: Number(e.target.value) || 20 })}
                    className="input-base"
                  />
                </div>
                <div>
                  <label className="block mb-1 font-medium">FPS tối đa ({cfg.max_fps})</label>
                  <input
                    type="range"
                    min={1}
                    max={15}
                    value={cfg.max_fps}
                    onChange={(e) => setCfg({ ...cfg, max_fps: Number(e.target.value) })}
                    className="w-full accent-blue-600 mt-2"
                  />
                </div>
              </div>

              <div>
                <div className="flex justify-between mb-1 font-medium">
                  <span>Độ nhạy chuyển động ROI ({cfg.motion_sensitivity}%)</span>
                </div>
                <input
                  type="range"
                  min={10}
                  max={100}
                  value={cfg.motion_sensitivity}
                  onChange={(e) => setCfg({ ...cfg, motion_sensitivity: Number(e.target.value) })}
                  className="w-full accent-blue-600"
                />
              </div>
            </div>

            {/* Pose Estimation & Actions */}
            <div className="p-4 rounded-2xl bg-slate-50/90 dark:bg-slate-800/60 border border-slate-200/80 dark:border-slate-700 space-y-3">
              <h4 className="font-bold text-slate-800 dark:text-slate-100">
                2. Pose Estimation (Té ngã) & Hành động
              </h4>
              <label className="flex items-center gap-2">
                <input
                  type="checkbox"
                  checked={cfg.detect_fall}
                  onChange={(e) => setCfg({ ...cfg, detect_fall: e.target.checked })}
                  className="accent-blue-600"
                />
                Bật phát hiện Té ngã (MediaPipe Pose 33 khớp)
              </label>

              <div>
                <div className="flex justify-between mb-1 font-medium">
                  <span>Độ nhạy góc nghiêng té ngã ({cfg.fall_angle_sensitivity}%)</span>
                </div>
                <input
                  type="range"
                  min={20}
                  max={95}
                  value={cfg.fall_angle_sensitivity}
                  onChange={(e) =>
                    setCfg({ ...cfg, fall_angle_sensitivity: Number(e.target.value) })
                  }
                  className="w-full accent-blue-600"
                />
              </div>

              <div>
                <label className="block mb-1 font-medium">Thời gian xác nhận té ngã (giây)</label>
                <input
                  type="number"
                  min={1}
                  max={30}
                  value={cfg.fall_confirm_sec}
                  onChange={(e) => setCfg({ ...cfg, fall_confirm_sec: Number(e.target.value) || 4 })}
                  className="input-base"
                />
              </div>

              <label className="flex items-center gap-2">
                <input
                  type="checkbox"
                  checked={cfg.detect_fire_smoke}
                  onChange={(e) => setCfg({ ...cfg, detect_fire_smoke: e.target.checked })}
                  className="accent-blue-600"
                />
                Bật phát hiện Cháy & Khói (Fire/Smoke)
              </label>

              <div>
                <label className="block mb-1 font-medium">Hồ sơ mô hình AI (ONNX)</label>
                <select
                  value={cfg.model_profile}
                  onChange={(e) => setCfg({ ...cfg, model_profile: e.target.value })}
                  className="input-base"
                >
                  <option value="yolox-nano">Nhẹ & Nhanh (YOLOX-Nano)</option>
                  <option value="yolox-s">Cân bằng (YOLOX-S)</option>
                  <option value="yolox-m">Chính xác cao (YOLOX-M)</option>
                </select>
              </div>

              <div className="space-y-1.5 pt-1">
                <label className="flex items-center gap-2">
                  <input
                    type="checkbox"
                    checked={cfg.sahi_enabled}
                    onChange={(e) => setCfg({ ...cfg, sahi_enabled: e.target.checked })}
                    className="accent-blue-600"
                  />
                  Cắt vùng ROI độ phân giải cao (SAHI)
                </label>
                <label className="flex items-center gap-2">
                  <input
                    type="checkbox"
                    checked={cfg.ppe_enabled}
                    onChange={(e) => setCfg({ ...cfg, ppe_enabled: e.target.checked })}
                    className="accent-blue-600"
                  />
                  Kiểm tra đồ bảo hộ PPE (Mũ & Áo phản quang)
                </label>
                <label className="flex items-center gap-2">
                  <input
                    type="checkbox"
                    checked={cfg.face_enabled}
                    onChange={(e) => setCfg({ ...cfg, face_enabled: e.target.checked })}
                    className="accent-blue-600"
                  />
                  Nhận diện khuôn mặt cục bộ (VIP / Blacklist)
                </label>
              </div>
            </div>
          </div>
        </div>
      </div>
    </div>
  );
};
