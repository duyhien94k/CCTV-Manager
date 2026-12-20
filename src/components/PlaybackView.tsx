import React, { useEffect, useMemo, useRef, useState } from "react";
import {
  Camera as CameraIcon,
  Download,
  FolderOpen,
  Grid2x2,
  HardDrive,
  Loader2,
  Lock,
  Play,
  RefreshCw,
  Search,
  ShieldCheck,
  Unlock,
} from "lucide-react";
import { api, toAssetUrl } from "../api";
import type {
  Camera,
  ExportClipResult,
  RecordingSegment,
  SdRecordingItem,
  SecurityEvent,
} from "../types";

interface PlaybackViewProps {
  cameras: Camera[];
  initialCameraId?: string;
  onNotify: (msg: string) => void;
}

function getLast7Days(): { iso: string; dayLabel: string; shortDate: string }[] {
  const days = ["CN", "Thứ 2", "Thứ 3", "Thứ 4", "Thứ 5", "Thứ 6", "Thứ 7"];
  const list = [];
  for (let i = 6; i >= 0; i--) {
    const d = new Date();
    d.setDate(d.getDate() - i);
    const yyyy = d.getFullYear();
    const mm = String(d.getMonth() + 1).padStart(2, "0");
    const dd = String(d.getDate()).padStart(2, "0");
    list.push({
      iso: `${yyyy}-${mm}-${dd}`,
      dayLabel: days[d.getDay()],
      shortDate: `${dd}/${mm}`,
    });
  }
  return list;
}

function fmtDuration(sec: number): string {
  if (!sec || sec <= 0) return "--";
  const m = Math.floor(sec / 60);
  const s = sec % 60;
  return m > 0 ? `${m}p${String(s).padStart(2, "0")}s` : `${s}s`;
}

export const PlaybackView: React.FC<PlaybackViewProps> = ({
  cameras,
  initialCameraId,
  onNotify,
}) => {
  const days = useMemo(() => getLast7Days(), []);
  const [selectedDate, setSelectedDate] = useState(days[days.length - 1].iso);
  const [mode, setMode] = useState<"sd" | "recordings" | "events">("sd");
  const [sync4, setSync4] = useState(false);
  const [selectedCam, setSelectedCam] = useState(initialCameraId || "all");
  const [eventType, setEventType] = useState("all");
  const [selectedHour, setSelectedHour] = useState<number | null>(null);

  useEffect(() => {
    if (initialCameraId) {
      setSelectedCam(initialCameraId);
    }
  }, [initialCameraId]);

  const [recType, setRecType] = useState("all");
  const [searchQuery, setSearchQuery] = useState("");
  const [sortOrder, setSortOrder] = useState<"desc" | "asc">("desc");

  const [recordings, setRecordings] = useState<RecordingSegment[]>([]);
  const [events, setEvents] = useState<SecurityEvent[]>([]);
  const [sdRecords, setSdRecords] = useState<SdRecordingItem[]>([]);
  const [loadingSd, setLoadingSd] = useState(false);
  const [sdError, setSdError] = useState<string | null>(null);

  const [activeRec, setActiveRec] = useState<RecordingSegment | null>(null);
  const [activeEvent, setActiveEvent] = useState<SecurityEvent | null>(null);
  const [activeSd, setActiveSd] = useState<SdRecordingItem | null>(null);
  const [sdStreamUrl, setSdStreamUrl] = useState<string | null>(null);
  const [loadingStream, setLoadingStream] = useState(false);

  const [speed, setSpeed] = useState(1);
  const [smartFast, setSmartFast] = useState(false);
  const [fromSec, setFromSec] = useState(0);
  const [toSec, setToSec] = useState("");
  const [privacyBlur, setPrivacyBlur] = useState(false);
  const [exporting, setExporting] = useState(false);
  const [lastExport, setLastExport] = useState<ExportClipResult | null>(null);

  const videoRef = useRef<HTMLVideoElement | null>(null);

  const loadLocalData = async () => {
    try {
      const [recs, evs] = await Promise.all([
        api.listRecordings(selectedDate, selectedCam, recType),
        api.listEvents(searchQuery, selectedDate, selectedCam, eventType),
      ]);
      const sortedRecs = sortOrder === "desc" ? recs : [...recs].reverse();
      const sortedEvs = sortOrder === "desc" ? evs : [...evs].reverse();
      setRecordings(sortedRecs);
      setEvents(sortedEvs);
      if (sortedRecs.length > 0 && !activeRec) {
        setActiveRec(sortedRecs[0]);
      }
    } catch (e) {
      onNotify(`Lỗi tải dữ liệu xem lại: ${e}`);
    }
  };

  const loadSdData = async () => {
    setLoadingSd(true);
    setSdError(null);
    try {
      const list = await api.listCameraSdRecordings(selectedCam, selectedDate);
      setSdRecords(list);
    } catch (e) {
      setSdRecords([]);
      setSdError(String(e));
    } finally {
      setLoadingSd(false);
    }
  };

  const loadAll = async () => {
    await Promise.all([loadLocalData(), loadSdData()]);
  };

  useEffect(() => {
    loadLocalData();
  }, [selectedDate, selectedCam, eventType, recType, searchQuery, sortOrder]);

  useEffect(() => {
    setSelectedHour(null);
    loadSdData();
  }, [selectedDate, selectedCam]);

  useEffect(() => {
    if (videoRef.current) {
      videoRef.current.playbackRate = smartFast ? 4 : speed;
    }
  }, [speed, smartFast, activeRec?.id, sdStreamUrl]);

  const filteredSdRecords = useMemo(() => {
    let arr = sdRecords.filter((r) => {
      if (recType !== "all" && r.rec_type !== recType) return false;
      if (selectedHour !== null) {
        const hr = Number(r.start_time.slice(11, 13));
        if (hr !== selectedHour) return false;
      }
      if (searchQuery.trim()) {
        const q = searchQuery.trim().toLowerCase();
        if (
          !r.camera_name.toLowerCase().includes(q) &&
          !r.start_time.toLowerCase().includes(q) &&
          !r.filename.toLowerCase().includes(q)
        ) {
          return false;
        }
      }
      return true;
    });
    if (sortOrder === "asc") {
      arr = [...arr].reverse();
    }
    return arr;
  }, [sdRecords, recType, selectedHour, searchQuery, sortOrder]);

  const handlePlaySdClip = async (item: SdRecordingItem) => {
    setActiveSd(item);
    setSdStreamUrl(null);
    setLoadingStream(true);
    try {
      const url = await api.prepareSdPlaybackStream(
        item.camera_id,
        item.start_time,
        item.end_time,
        item.source_protocol,
        item.playback_uri
      );
      setSdStreamUrl(url);
    } catch (e) {
      onNotify(`Không thể phát clip thẻ nhớ: ${e}`);
    } finally {
      setLoadingStream(false);
    }
  };

  const stepFrame = (delta: number) => {
    if (!videoRef.current) return;
    videoRef.current.pause();
    videoRef.current.currentTime = Math.max(0, videoRef.current.currentTime + delta * 0.04);
  };

  const handleCaptureFrame = () => {
    if (!videoRef.current) return;
    const v = videoRef.current;
    const canvas = document.createElement("canvas");
    canvas.width = v.videoWidth || 1280;
    canvas.height = v.videoHeight || 720;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    ctx.drawImage(v, 0, 0, canvas.width, canvas.height);
    const a = document.createElement("a");
    a.href = canvas.toDataURL("image/jpeg", 0.92);
    a.download = `playback_frame_${Date.now()}.jpg`;
    a.click();
    onNotify("Đã chụp ảnh khung hình phát lại");
  };

  const handleExportClip = async () => {
    if (mode === "sd") {
      if (!activeSd) {
        onNotify("Hãy chọn một đoạn video trên thẻ nhớ để tải & xuất clip MP4");
        return;
      }
      setExporting(true);
      onNotify("Đang tải clip từ thẻ nhớ camera và chuyển sang MP4...");
      try {
        const res = await api.exportSdClip(
          activeSd.camera_id,
          activeSd.start_time,
          activeSd.end_time,
          activeSd.source_protocol,
          activeSd.playback_uri
        );
        setLastExport(res);
        onNotify(`Lưu clip thẻ nhớ MP4 thành công! SHA-256: ${res.sha256.slice(0, 16)}...`);
      } catch (e) {
        onNotify(`Lỗi xuất clip thẻ nhớ: ${e}`);
      } finally {
        setExporting(false);
      }
      return;
    }

    if (!activeRec) {
      onNotify("Hãy chọn một đoạn video ghi hình để xuất clip MP4");
      return;
    }
    setExporting(true);
    try {
      const endVal = toSec.trim() ? Number(toSec) : null;
      const res = await api.exportEvidenceClip(
        activeRec.file_path,
        fromSec,
        endVal,
        privacyBlur
      );
      setLastExport(res);
      onNotify(`Xuất clip MP4 thành công! SHA-256: ${res.sha256.slice(0, 16)}...`);
    } catch (e) {
      onNotify(`Lỗi xuất clip: ${e}`);
    } finally {
      setExporting(false);
    }
  };

  const handleToggleLock = async (rec: RecordingSegment) => {
    try {
      await api.toggleRecordingLock(rec.id, !rec.locked);
      setRecordings((prev) =>
        prev.map((r) => (r.id === rec.id ? { ...r, locked: !r.locked } : r))
      );
      onNotify(rec.locked ? "Đã mở khóa bản ghi" : "Đã khóa bảo vệ bản ghi chống ghi đè");
    } catch (e) {
      onNotify(String(e));
    }
  };

  // Timeline 24h coverage buckets (reflects SD card when in "sd" mode, or local recordings/events)
  const timelineBuckets = useMemo(() => {
    const arr = Array.from({ length: 24 }, () => "none" as "none" | "24x7" | "motion" | "ai");
    if (mode === "sd") {
      for (const r of sdRecords) {
        const hr = Number(r.start_time.slice(11, 13));
        if (!Number.isNaN(hr) && hr >= 0 && hr < 24) {
          arr[hr] =
            r.rec_type === "alarm"
              ? "ai"
              : r.rec_type === "motion"
                ? "motion"
                : arr[hr] === "none"
                  ? "24x7"
                  : arr[hr];
        }
      }
      return arr;
    }
    for (const r of recordings) {
      const hr = Number(r.start_time.slice(11, 13));
      if (!Number.isNaN(hr) && hr >= 0 && hr < 24) {
        arr[hr] = (r.rec_type as "24x7" | "motion" | "ai") || "24x7";
      }
    }
    for (const e of events) {
      const hr = Number(e.created_at.slice(11, 13));
      if (!Number.isNaN(hr) && hr >= 0 && hr < 24) {
        arr[hr] = "ai";
      }
    }
    return arr;
  }, [mode, sdRecords, recordings, events]);

  const canExport = mode === "sd" ? !!activeSd : !!activeRec;

  return (
    <div className="h-full flex flex-col gap-3 p-4 overflow-y-auto">
      {/* Header */}
      <div className="glass-card p-4 flex flex-wrap items-center justify-between gap-3">
        <div>
          <h2 className="text-sm font-bold text-slate-800 dark:text-slate-100">
            Xem lại (Thẻ nhớ Camera &amp; Ổ cứng PC)
          </h2>
          <p className="text-xs text-slate-500 dark:text-slate-400">
            Xem trực tiếp đoạn ghi chuyển động trên thẻ nhớ MicroSD camera (IMOU / Dahua / Hikvision), bản ghi PC, Timeline 24h và xuất clip MP4 kèm SHA-256.
          </p>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <div className="flex p-1 rounded-xl bg-slate-100 dark:bg-slate-800">
            <button
              onClick={() => {
                setSync4(false);
                setMode("sd");
              }}
              className={`px-3 py-1.5 rounded-lg text-xs font-semibold transition flex items-center gap-1.5 ${
                mode === "sd"
                  ? "bg-blue-600 text-white shadow-sm"
                  : "text-slate-600 dark:text-slate-300"
              }`}
            >
              <HardDrive className="w-3.5 h-3.5" />
              Thẻ nhớ Camera ({sdRecords.length})
            </button>
            <button
              onClick={() => setMode("recordings")}
              className={`px-3 py-1.5 rounded-lg text-xs font-semibold transition ${
                mode === "recordings"
                  ? "bg-blue-600 text-white shadow-sm"
                  : "text-slate-600 dark:text-slate-300"
              }`}
            >
              Ghi hình PC ({recordings.length})
            </button>
            <button
              onClick={() => {
                setSync4(false);
                setMode("events");
              }}
              className={`px-3 py-1.5 rounded-lg text-xs font-semibold transition ${
                mode === "events"
                  ? "bg-blue-600 text-white shadow-sm"
                  : "text-slate-600 dark:text-slate-300"
              }`}
            >
              Sự kiện &amp; ảnh tĩnh ({events.length})
            </button>
          </div>

          {mode === "recordings" && (
            <button
              onClick={() => setSync4((v) => !v)}
              className={sync4 ? "btn-primary" : "btn-secondary"}
            >
              <Grid2x2 className="w-3.5 h-3.5" />
              Đồng bộ 4 kênh
            </button>
          )}

          <button
            onClick={() => api.openFolderInExplorer("recordings")}
            className="btn-secondary"
          >
            <FolderOpen className="w-3.5 h-3.5" />
            Thư mục ghi hình
          </button>

          <button onClick={loadAll} className="btn-primary">
            <RefreshCw className={`w-3.5 h-3.5 ${loadingSd ? "animate-spin" : ""}`} />
            Làm mới
          </button>
        </div>
      </div>

      {/* 7-day strip + Filter bar */}
      <div className="glass-card p-4 space-y-3">
        <div className="grid grid-cols-2 sm:grid-cols-4 lg:grid-cols-8 gap-2 items-center">
          <div>
            <label className="block text-[11px] font-semibold text-slate-500 mb-1">Ngày</label>
            <input
              type="date"
              value={selectedDate}
              onChange={(e) => setSelectedDate(e.target.value)}
              className="input-base"
            />
          </div>
          {days.map((d) => {
            const active = selectedDate === d.iso;
            return (
              <button
                key={d.iso}
                onClick={() => setSelectedDate(d.iso)}
                className={`py-2 px-3 rounded-xl border text-center transition ${
                  active
                    ? "bg-blue-50 dark:bg-blue-950/60 border-blue-400 text-blue-700 dark:text-blue-300"
                    : "bg-white dark:bg-slate-800/80 border-slate-200 dark:border-slate-700 text-slate-700 dark:text-slate-300 hover:border-blue-300"
                }`}
              >
                <div className="text-xs font-bold">{d.dayLabel}</div>
                <div className="text-[11px] opacity-80">{d.shortDate}</div>
              </button>
            );
          })}
        </div>

        <div className="grid grid-cols-2 md:grid-cols-4 gap-3">
          <div>
            <label className="block text-[11px] font-semibold text-slate-500 mb-1">
              Chọn nhanh camera
            </label>
            <select
              value={selectedCam}
              onChange={(e) => setSelectedCam(e.target.value)}
              className="input-base"
            >
              <option value="all">Tất cả camera</option>
              {cameras.map((c) => (
                <option key={c.id} value={c.id}>
                  {c.name}
                </option>
              ))}
            </select>
          </div>
          <div>
            <label className="block text-[11px] font-semibold text-slate-500 mb-1">
              Loại sự kiện AI
            </label>
            <select
              value={eventType}
              onChange={(e) => setEventType(e.target.value)}
              className="input-base"
            >
              <option value="all">Tất cả</option>
              <option value="person">Phát hiện Người</option>
              <option value="vehicle">Phương tiện</option>
              <option value="fall">Té ngã (Pose)</option>
              <option value="fire">Cháy / Khói</option>
              <option value="tripwire">Vượt rào Tripwire</option>
              <option value="lpr">Biển số LPR</option>
            </select>
          </div>
          <div>
            <label className="block text-[11px] font-semibold text-slate-500 mb-1">
              Loại ghi hình
            </label>
            <select
              value={recType}
              onChange={(e) => setRecType(e.target.value)}
              className="input-base"
            >
              <option value="all">Tất cả</option>
              <option value="motion">Chuyển động</option>
              <option value="24x7">Liên tục 24/7</option>
              <option value="alarm">Báo động / AI</option>
            </select>
          </div>
          <div>
            <label className="block text-[11px] font-semibold text-slate-500 mb-1">
              Tìm kiếm nhanh
            </label>
            <div className="relative">
              <Search className="w-3.5 h-3.5 text-slate-400 absolute left-3 top-1/2 -translate-y-1/2 pointer-events-none" />
              <input
                value={searchQuery}
                onChange={(e) => setSearchQuery(e.target.value)}
                placeholder="Tìm theo giờ, camera, mô tả..."
                className="input-base pl-9"
              />
            </div>
          </div>
        </div>
      </div>

      {/* Main Split: Player + Timeline | Library */}
      <div className="grid grid-cols-1 lg:grid-cols-12 gap-3 flex-1 min-h-[420px]">
        {/* Left: Player + Controls + Timeline 24h */}
        <div className="lg:col-span-7 glass-card p-4 flex flex-col gap-3">
          {sync4 && mode === "recordings" ? (
            <div className="grid grid-cols-2 grid-rows-2 gap-2 aspect-video bg-slate-950 rounded-xl p-1.5">
              {[0, 1, 2, 3].map((i) => {
                const seg = recordings[i];
                return (
                  <div
                    key={i}
                    className="relative bg-slate-900 rounded-lg overflow-hidden flex items-center justify-center"
                  >
                    {seg ? (
                      <video
                        src={toAssetUrl(seg.file_path)}
                        controls
                        className="w-full h-full object-contain"
                      />
                    ) : (
                      <span className="text-[11px] text-slate-500">Kênh đồng bộ #{i + 1}</span>
                    )}
                  </div>
                );
              })}
            </div>
          ) : (
            <div className="aspect-video bg-slate-950 rounded-xl overflow-hidden flex items-center justify-center relative">
              {mode === "sd" ? (
                loadingStream ? (
                  <div className="flex flex-col items-center gap-2 text-xs text-slate-300">
                    <Loader2 className="w-6 h-6 animate-spin text-blue-400" />
                    <span>Đang tải luồng phát lại từ thẻ nhớ camera...</span>
                  </div>
                ) : sdStreamUrl ? (
                  <>
                    <video
                      key={sdStreamUrl}
                      ref={videoRef}
                      src={sdStreamUrl}
                      controls
                      autoPlay
                      playsInline
                      className={`w-full h-full object-contain ${privacyBlur ? "blur-sm" : ""}`}
                    />
                    {activeSd && (
                      <div className="absolute top-2.5 left-2.5 px-2.5 py-1 rounded-lg bg-slate-950/75 text-white text-[11px] font-semibold pointer-events-none flex items-center gap-1.5">
                        <span className="w-2 h-2 rounded-full bg-amber-400" />
                        SD · {activeSd.camera_name} · {activeSd.start_time.slice(11)} → {activeSd.end_time.slice(11)}
                      </div>
                    )}
                  </>
                ) : (
                  <div className="text-xs text-slate-400 text-center px-6 space-y-1.5">
                    <HardDrive className="w-7 h-7 mx-auto opacity-50" />
                    <div>
                      Chọn bất kỳ đoạn ghi chuyển động nào trên thẻ nhớ ở danh sách bên phải để phát lại ngay.
                    </div>
                  </div>
                )
              ) : mode === "events" && activeEvent?.snapshot_path ? (
                <img
                  src={toAssetUrl(activeEvent.snapshot_path)}
                  alt={activeEvent.summary}
                  className={`w-full h-full object-contain ${privacyBlur ? "blur-sm" : ""}`}
                />
              ) : activeRec ? (
                <video
                  ref={videoRef}
                  src={toAssetUrl(activeRec.file_path)}
                  controls
                  className={`w-full h-full object-contain ${privacyBlur ? "blur-sm" : ""}`}
                />
              ) : (
                <div className="text-xs text-slate-400 text-center px-4">
                  Chọn video ghi hình hoặc sự kiện AI ở danh sách bên phải để phát lại.
                </div>
              )}
            </div>
          )}

          {/* Timeline 24h (clickable hour filter in SD mode!) */}
          <div className="space-y-1">
            <div className="flex flex-wrap justify-between items-center gap-2 text-[10px] text-slate-500 font-semibold">
              <div className="flex items-center gap-2">
                <span>
                  Timeline 24h ({selectedDate})
                  {mode === "sd" && " · Bấm vào khung giờ để lọc"}
                </span>
                {selectedHour !== null && (
                  <button
                    onClick={() => setSelectedHour(null)}
                    className="px-1.5 py-0.5 rounded bg-blue-100 dark:bg-blue-900/60 text-blue-700 dark:text-blue-300 text-[10px]"
                  >
                    Đang lọc {String(selectedHour).padStart(2, "0")}:00 ×
                  </button>
                )}
              </div>
              <div className="flex items-center gap-3">
                <span className="flex items-center gap-1">
                  <span className="w-2 h-2 rounded-sm bg-blue-500" /> 24/7
                </span>
                <span className="flex items-center gap-1">
                  <span className="w-2 h-2 rounded-sm bg-amber-400" /> Chuyển động
                </span>
                <span className="flex items-center gap-1">
                  <span className="w-2 h-2 rounded-sm bg-rose-500" /> Báo động / AI
                </span>
              </div>
            </div>
            <div className="grid grid-cols-24 gap-0.5 h-6 bg-slate-100 dark:bg-slate-800 rounded-lg p-0.5">
              {timelineBuckets.map((kind, hr) => {
                const bg =
                  kind === "ai"
                    ? "bg-rose-500"
                    : kind === "motion"
                      ? "bg-amber-400"
                      : kind === "24x7"
                        ? "bg-blue-500"
                        : "bg-slate-200/70 dark:bg-slate-700/60";
                const isSelected = selectedHour === hr;
                return (
                  <button
                    type="button"
                    key={hr}
                    onClick={() =>
                      mode === "sd" && setSelectedHour((prev) => (prev === hr ? null : hr))
                    }
                    title={`${String(hr).padStart(2, "0")}:00–${String(hr).padStart(2, "0")}:59 (${kind})`}
                    className={`${bg} rounded-sm transition hover:opacity-80 ${
                      isSelected ? "ring-2 ring-blue-500 ring-offset-1" : ""
                    }`}
                  />
                );
              })}
            </div>
            <div className="flex justify-between text-[9px] text-slate-400 tabular-nums">
              <span>00:00</span>
              <span>06:00</span>
              <span>12:00</span>
              <span>18:00</span>
              <span>23:59</span>
            </div>
          </div>

          {/* Playback controls + Evidence Export */}
          <div className="p-3 rounded-xl bg-slate-50 dark:bg-slate-800/70 border border-slate-200/80 dark:border-slate-700 space-y-2.5">
            <div className="flex flex-wrap items-center gap-2 text-xs">
              <button onClick={() => stepFrame(-1)} className="btn-secondary px-2 py-1">
                -1f
              </button>
              <button onClick={() => stepFrame(1)} className="btn-secondary px-2 py-1">
                +1f
              </button>
              <span className="text-slate-500 ml-1">Tốc độ:</span>
              {[1, 2, 4, 8].map((s) => (
                <button
                  key={s}
                  onClick={() => {
                    setSmartFast(false);
                    setSpeed(s);
                  }}
                  className={`px-2.5 py-1 rounded-lg text-xs font-bold transition ${
                    !smartFast && speed === s
                      ? "bg-blue-600 text-white"
                      : "bg-white dark:bg-slate-700 text-slate-600 dark:text-slate-200 border border-slate-200 dark:border-slate-600"
                  }`}
                >
                  {s}x
                </button>
              ))}
              <label className="flex items-center gap-1.5 ml-2 text-slate-700 dark:text-slate-200 font-medium">
                <input
                  type="checkbox"
                  checked={smartFast}
                  onChange={(e) => setSmartFast(e.target.checked)}
                  className="accent-blue-600"
                />
                Tua thông minh 4x
              </label>
            </div>

            <div className="flex flex-wrap items-center gap-2 text-xs pt-2 border-t border-slate-200/70 dark:border-slate-700">
              <button onClick={handleCaptureFrame} className="btn-secondary">
                <CameraIcon className="w-3.5 h-3.5" />
                Chụp khung hình
              </button>
              {mode === "recordings" && (
                <>
                  <span className="text-slate-500">Từ (s):</span>
                  <input
                    type="number"
                    min={0}
                    value={fromSec}
                    onChange={(e) => setFromSec(Number(e.target.value) || 0)}
                    className="input-base w-16 py-1"
                  />
                  <span className="text-slate-500">Đến (s):</span>
                  <input
                    value={toSec}
                    onChange={(e) => setToSec(e.target.value)}
                    placeholder="Hết"
                    className="input-base w-16 py-1"
                  />
                </>
              )}
              <label className="flex items-center gap-1.5 text-slate-700 dark:text-slate-200">
                <input
                  type="checkbox"
                  checked={privacyBlur}
                  onChange={(e) => setPrivacyBlur(e.target.checked)}
                  className="accent-blue-600"
                />
                Che mờ riêng tư
              </label>
              <button
                onClick={handleExportClip}
                disabled={exporting || !canExport}
                className="btn-primary ml-auto"
              >
                <Download className="w-3.5 h-3.5" />
                {exporting
                  ? "Đang lưu..."
                  : mode === "sd"
                    ? "Tải clip MP4 (SHA-256)"
                    : "Xuất clip MP4"}
              </button>
            </div>

            {lastExport && (
              <div className="p-2.5 rounded-lg bg-emerald-50 dark:bg-emerald-950/50 border border-emerald-200 dark:border-emerald-800 text-[11px] text-emerald-800 dark:text-emerald-200 flex items-center gap-2">
                <ShieldCheck className="w-4 h-4 shrink-0 text-emerald-600" />
                <div className="min-w-0">
                  <div className="font-semibold truncate">{lastExport.output_path}</div>
                  <div className="font-mono text-[10px] opacity-85 truncate">
                    SHA-256: {lastExport.sha256}
                  </div>
                </div>
              </div>
            )}
          </div>
        </div>

        {/* Right: SD Card / Recordings / Events Library */}
        <div className="lg:col-span-5 glass-card p-4 flex flex-col overflow-hidden">
          <div className="flex items-center justify-between gap-2 mb-3">
            <h3 className="text-xs font-bold text-slate-800 dark:text-slate-100">
              {mode === "sd"
                ? `Bản ghi trên Thẻ nhớ Camera (${filteredSdRecords.length})`
                : mode === "recordings"
                  ? `Thư viện Video ghi hình PC (${recordings.length})`
                  : `Thư viện Sự kiện & Ảnh tĩnh (${events.length})`}
            </h3>
            <select
              value={sortOrder}
              onChange={(e) => setSortOrder(e.target.value as "desc" | "asc")}
              className="input-base w-auto py-1 text-[11px]"
            >
              <option value="desc">Mới nhất trước</option>
              <option value="asc">Cũ nhất trước</option>
            </select>
          </div>

          <div className="flex-1 overflow-y-auto space-y-2 pr-1">
            {mode === "sd" ? (
              loadingSd ? (
                <div className="text-center text-xs text-slate-400 py-14 flex flex-col items-center gap-2">
                  <Loader2 className="w-5 h-5 animate-spin text-blue-500" />
                  <span>Đang quét thẻ nhớ MicroSD trên camera...</span>
                </div>
              ) : filteredSdRecords.length === 0 ? (
                <div className="text-center text-xs text-slate-400 py-12 px-4 space-y-2">
                  <div>
                    {sdError
                      ? `Không đọc được thẻ nhớ: ${sdError}`
                      : `Không có đoạn ghi nào trên thẻ nhớ camera ngày ${selectedDate}.`}
                  </div>
                  <div className="text-[11px] opacity-80">
                    Với camera IMOU / Dahua Wi-Fi, cần có thư viện Dahua NetSDK trong thư mục{" "}
                    <span className="font-mono">sdk/dahua/</span>.
                  </div>
                </div>
              ) : (
                filteredSdRecords.map((item) => {
                  const isActive = activeSd?.id === item.id;
                  const typeBadge =
                    item.rec_type === "motion"
                      ? "bg-amber-100 dark:bg-amber-950/60 text-amber-700 dark:text-amber-300"
                      : item.rec_type === "alarm"
                        ? "bg-rose-100 dark:bg-rose-950/60 text-rose-700 dark:text-rose-300"
                        : "bg-blue-100 dark:bg-blue-950/60 text-blue-700 dark:text-blue-300";
                  const typeLabel =
                    item.rec_type === "motion"
                      ? "Chuyển động"
                      : item.rec_type === "alarm"
                        ? "Báo động"
                        : "Liên tục";
                  return (
                    <div
                      key={item.id}
                      onClick={() => handlePlaySdClip(item)}
                      className={`p-3 rounded-xl border cursor-pointer transition flex items-center justify-between gap-2 ${
                        isActive
                          ? "bg-blue-50 dark:bg-blue-950/50 border-blue-400"
                          : "bg-slate-50/80 dark:bg-slate-800/60 border-slate-200/80 dark:border-slate-700 hover:border-blue-300"
                      }`}
                    >
                      <div className="min-w-0">
                        <div className="flex items-center gap-1.5">
                          <span className="text-xs font-bold text-slate-800 dark:text-slate-100 truncate">
                            {item.camera_name}
                          </span>
                          <span className={`px-1.5 py-0.5 rounded-full text-[10px] font-bold ${typeBadge}`}>
                            {typeLabel}
                          </span>
                        </div>
                        <div className="text-[11px] text-slate-500 mt-0.5 tabular-nums">
                          {item.start_time.slice(11)} → {item.end_time.slice(11)} ·{" "}
                          {fmtDuration(item.duration_sec)}
                          {item.size_bytes > 0
                            ? ` · ${(item.size_bytes / 1024 / 1024).toFixed(1)} MB`
                            : ""}
                        </div>
                      </div>
                      <span
                        className={`p-1.5 rounded-lg border shrink-0 ${
                          isActive
                            ? "bg-blue-600 border-blue-600 text-white"
                            : "bg-white dark:bg-slate-700 border-slate-200 dark:border-slate-600 text-blue-600 dark:text-blue-300"
                        }`}
                      >
                        <Play className="w-3.5 h-3.5" />
                      </span>
                    </div>
                  );
                })
              )
            ) : mode === "recordings" ? (
              recordings.length === 0 ? (
                <div className="text-center text-xs text-slate-400 py-14">
                  Không có video ghi hình trên ổ cứng PC ngày {selectedDate}. Hãy chuyển sang tab{" "}
                  <b>Thẻ nhớ Camera</b> để xem video lưu trên thẻ MicroSD.
                </div>
              ) : (
                recordings.map((rec) => (
                  <div
                    key={rec.id}
                    onClick={() => setActiveRec(rec)}
                    className={`p-3 rounded-xl border cursor-pointer transition flex items-center justify-between gap-2 ${
                      activeRec?.id === rec.id
                        ? "bg-blue-50 dark:bg-blue-950/50 border-blue-400"
                        : "bg-slate-50/80 dark:bg-slate-800/60 border-slate-200/80 dark:border-slate-700 hover:border-blue-300"
                    }`}
                  >
                    <div className="min-w-0">
                      <div className="text-xs font-bold text-slate-800 dark:text-slate-100 truncate">
                        {rec.camera_name}
                      </div>
                      <div className="text-[11px] text-slate-500 mt-0.5">
                        {rec.start_time} · {(rec.size_bytes / 1024 / 1024).toFixed(1)} MB
                      </div>
                    </div>
                    <button
                      onClick={(e) => {
                        e.stopPropagation();
                        handleToggleLock(rec);
                      }}
                      title={rec.locked ? "Mở khóa bảo vệ" : "Khóa bảo vệ bằng chứng"}
                      className={`p-1.5 rounded-lg border ${
                        rec.locked
                          ? "bg-amber-50 border-amber-300 text-amber-600"
                          : "bg-white dark:bg-slate-700 border-slate-200 dark:border-slate-600 text-slate-400"
                      }`}
                    >
                      {rec.locked ? <Lock className="w-3.5 h-3.5" /> : <Unlock className="w-3.5 h-3.5" />}
                    </button>
                  </div>
                ))
              )
            ) : events.length === 0 ? (
              <div className="text-center text-xs text-slate-400 py-14">
                Không có sự kiện hay ảnh tĩnh trong thời gian và bộ lọc đã chọn.
              </div>
            ) : (
              events.map((ev) => (
                <div
                  key={ev.id}
                  onClick={() => setActiveEvent(ev)}
                  className={`p-3 rounded-xl border cursor-pointer transition space-y-1 ${
                    activeEvent?.id === ev.id
                      ? "bg-blue-50 dark:bg-blue-950/50 border-blue-400"
                      : "bg-slate-50/80 dark:bg-slate-800/60 border-slate-200/80 dark:border-slate-700 hover:border-blue-300"
                  }`}
                >
                  <div className="flex items-center justify-between gap-2">
                    <span className="text-xs font-bold text-slate-800 dark:text-slate-100 truncate">
                      {ev.summary}
                    </span>
                    <span className="px-2 py-0.5 rounded-full bg-blue-100 dark:bg-blue-900/60 text-blue-700 dark:text-blue-300 text-[10px] font-bold uppercase">
                      {ev.event_type}
                    </span>
                  </div>
                  {ev.gemini_analysis && (
                    <p className="text-[11px] text-slate-600 dark:text-slate-300 line-clamp-2">
                      {ev.gemini_analysis}
                    </p>
                  )}
                  <div className="text-[10px] text-slate-400 flex justify-between">
                    <span>{ev.camera_name}</span>
                    <span>{ev.created_at}</span>
                  </div>
                </div>
              ))
            )}
          </div>
        </div>
      </div>
    </div>
  );
};
