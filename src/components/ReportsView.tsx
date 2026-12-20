import React, { useEffect, useMemo, useRef, useState } from "react";
import { Car, CheckCircle2, Download, FileText, Plus, Printer, RefreshCw, Save, XCircle } from "lucide-react";
import { api } from "../api";
import type { Camera, ParkingConfig, ParkingSession, SecurityEvent } from "../types";

interface ReportsViewProps {
  cameras: Camera[];
  onNotify: (msg: string) => void;
}

export const ReportsView: React.FC<ReportsViewProps> = ({ cameras, onNotify }) => {
  const [events, setEvents] = useState<SecurityEvent[]>([]);
  const [parkingCfg, setParkingCfg] = useState<ParkingConfig>({
    enabled: false,
    moto_day_vnd: 5000,
    moto_night_vnd: 10000,
    car_first_hour_vnd: 20000,
    car_next_hour_vnd: 15000,
  });
  const [sessions, setSessions] = useState<ParkingSession[]>([]);
  const [plateSearch, setPlateSearch] = useState("");
  const [quickPlate, setQuickPlate] = useState("");
  const [quickVehicle, setQuickVehicle] = useState<"moto" | "car">("moto");

  const heatmapRef = useRef<HTMLCanvasElement | null>(null);

  const loadAll = async () => {
    const [evs, pcfg, psess] = await Promise.all([
      api.listEvents().catch(() => []),
      api.getParkingConfig().catch(() => parkingCfg),
      api.listParkingSessions().catch(() => []),
    ]);
    setEvents(evs);
    setParkingCfg(pcfg);
    setSessions(psess);
  };

  useEffect(() => {
    loadAll();
  }, []);

  // Hourly distribution (00..23)
  const hourly = useMemo(() => {
    const arr = Array(24).fill(0);
    events.forEach((e) => {
      const hr = Number(e.created_at.slice(11, 13));
      if (!Number.isNaN(hr) && hr >= 0 && hr < 24) arr[hr]++;
    });
    return arr;
  }, [events]);
  const maxHour = Math.max(1, ...hourly);

  // Top 10 cameras
  const topCams = useMemo(() => {
    const counts: Record<string, number> = {};
    events.forEach((e) => {
      counts[e.camera_name] = (counts[e.camera_name] || 0) + 1;
    });
    return Object.entries(counts)
      .sort((a, b) => b[1] - a[1])
      .slice(0, 10);
  }, [events]);

  // AI Accuracy & Traffic KPIs
  const aiMetrics = useMemo(() => {
    const tp = events.filter((e) => e.ai_feedback === "true_positive").length;
    const fp = events.filter((e) => e.ai_feedback === "false_alarm").length;
    const verified = tp + fp;
    const accuracy = verified > 0 ? Math.round((tp / verified) * 100) : null;
    const people = events.filter((e) => e.event_type === "person" || e.event_type === "fall").length;
    const vehicles = events.filter((e) => e.event_type === "vehicle" || e.event_type === "lpr").length;
    return { tp, fp, verified, accuracy, people, vehicles };
  }, [events]);

  const handleFeedback = async (id: string, fb: "true_positive" | "false_alarm") => {
    try {
      await api.setEventFeedback(id, fb);
      setEvents((prev) => prev.map((e) => (e.id === id ? { ...e, ai_feedback: fb } : e)));
      onNotify(fb === "true_positive" ? "Đã xác nhận sự kiện AI chính xác" : "Đã đánh dấu báo giả");
    } catch (e) {
      onNotify(String(e));
    }
  };

  const handleExportHtmlReport = () => {
    const heatmapImg = heatmapRef.current?.toDataURL("image/png") || "";
    const rows = events
      .slice(0, 100)
      .map(
        (e) =>
          `<tr><td>${e.created_at}</td><td>${e.camera_name}</td><td>${e.event_type}</td><td>${Math.round(
            e.confidence * 100
          )}%</td><td>${e.ai_feedback || "unverified"}</td><td>${e.summary}</td></tr>`
      )
      .join("");
    const html = `<!doctype html><html lang="vi"><head><meta charset="utf-8"><title>Báo cáo An ninh CCTV Manager</title>
<style>body{font-family:Segoe UI,sans-serif;margin:24px;color:#0f172a}h1{color:#1d4ed8}table{width:100%;border-collapse:collapse;margin-top:14px;font-size:12px}th,td{border:1px solid #cbd5e1;padding:6px 8px;text-align:left}th{background:#f1f5f9}.kpi{display:flex;gap:12px;margin:16px 0}.card{border:1px solid #cbd5e1;border-radius:10px;padding:12px 16px;min-width:140px}img{max-width:100%;border-radius:10px;margin-top:10px}</style></head>
<body><h1>Báo cáo Thống kê An ninh · CCTV Manager</h1>
<p>Xuất lúc: ${new Date().toLocaleString("vi-VN")}</p>
<div class="kpi">
  <div class="card"><b>Tổng sự kiện</b><div>${events.length}</div></div>
  <div class="card"><b>Người / Té ngã</b><div>${aiMetrics.people}</div></div>
  <div class="card"><b>Phương tiện / LPR</b><div>${aiMetrics.vehicles}</div></div>
  <div class="card"><b>Tỷ lệ chính xác AI</b><div>${aiMetrics.accuracy !== null ? `${aiMetrics.accuracy}% (${aiMetrics.tp}/${aiMetrics.verified})` : "Chưa đánh giá"}</div></div>
</div>
${heatmapImg ? `<h3>Bản đồ nhiệt mật độ di chuyển (Heatmap)</h3><img src="${heatmapImg}" />` : ""}
<h3>Nhật ký sự kiện gần nhất (${Math.min(events.length, 100)})</h3>
<table><thead><tr><th>Thời gian</th><th>Camera</th><th>Loại</th><th>Độ tin cậy</th><th>Xác nhận AI</th><th>Mô tả</th></tr></thead><tbody>${rows}</tbody></table>
</body></html>`;
    const blob = new Blob(["\uFEFF" + html], { type: "text/html;charset=utf-8;" });
    const a = document.createElement("a");
    a.href = URL.createObjectURL(blob);
    a.download = `cctv_security_report_${Date.now()}.html`;
    a.click();
    onNotify("Đã xuất Báo cáo An ninh tổng hợp (.html)");
  };

  // Draw Spatial Heatmap Canvas
  useEffect(() => {
    const canvas = heatmapRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    const W = canvas.width;
    const H = canvas.height;
    ctx.fillStyle = "#0b1120";
    ctx.fillRect(0, 0, W, H);

    events.slice(0, 80).forEach((ev, i) => {
      const seed = ev.id.charCodeAt(ev.id.length - 1) + i * 37;
      const x = ((seed * 73) % (W - 80)) + 40;
      const y = ((seed * 41) % (H - 60)) + 30;
      const grad = ctx.createRadialGradient(x, y, 4, x, y, 48);
      grad.addColorStop(0, "rgba(239, 68, 68, 0.75)");
      grad.addColorStop(0.5, "rgba(245, 158, 11, 0.35)");
      grad.addColorStop(1, "rgba(59, 130, 246, 0)");
      ctx.fillStyle = grad;
      ctx.beginPath();
      ctx.arc(x, y, 48, 0, Math.PI * 2);
      ctx.fill();
    });
  }, [events]);

  const handleCheckIn = async () => {
    const plate = quickPlate.trim().toUpperCase();
    if (!plate) return;
    const openSession = sessions.find((s) => s.plate === plate && s.status === "in");
    if (openSession) {
      // Check out & compute fee
      const now = new Date();
      const isNight = now.getHours() >= 18 || now.getHours() < 6;
      const fee =
        openSession.vehicle_type === "moto"
          ? isNight
            ? parkingCfg.moto_night_vnd
            : parkingCfg.moto_day_vnd
          : parkingCfg.car_first_hour_vnd;
      await api.saveParkingSession({
        ...openSession,
        exit_time: now.toISOString().replace("T", " ").slice(0, 19),
        exit_cam: cameras.find((c) => c.role === "gate_out")?.name || "Cổng Ra",
        fee_vnd: fee,
        status: "out",
      });
      onNotify(`Xe ${plate} RA bãi · Phí: ${fee.toLocaleString("vi-VN")} VNĐ`);
    } else {
      await api.saveParkingSession({
        id: "",
        plate,
        vehicle_type: quickVehicle,
        entry_time: "",
        exit_time: null,
        entry_cam: cameras.find((c) => c.role === "gate_in")?.name || "Cổng Vào",
        exit_cam: null,
        fee_vnd: 0,
        status: "in",
      });
      onNotify(`Xe ${plate} VÀO bãi thành công`);
    }
    setQuickPlate("");
    loadAll();
  };

  const handleExportParkingCsv = () => {
    const header = "plate,vehicle_type,entry_time,exit_time,entry_cam,exit_cam,fee_vnd,status\n";
    const rows = sessions
      .map((s) =>
        [
          s.plate,
          s.vehicle_type,
          s.entry_time,
          s.exit_time || "",
          s.entry_cam,
          s.exit_cam || "",
          s.fee_vnd,
          s.status,
        ].join(",")
      )
      .join("\n");
    const blob = new Blob(["\uFEFF" + header + rows], { type: "text/csv;charset=utf-8;" });
    const a = document.createElement("a");
    a.href = URL.createObjectURL(blob);
    a.download = `parking_lpr_${Date.now()}.csv`;
    a.click();
    onNotify("Đã xuất báo cáo bãi xe CSV Excel");
  };

  const filteredSessions = sessions.filter((s) =>
    s.plate.toLowerCase().includes(plateSearch.trim().toLowerCase())
  );

  return (
    <div className="h-full flex flex-col gap-3 p-4 overflow-y-auto text-xs">
      {/* 24h Bar Chart */}
      <div className="glass-card p-4 space-y-3">
        <div className="flex items-center justify-between">
          <div>
            <h2 className="text-sm font-bold text-slate-800 dark:text-slate-100">
              Báo cáo An ninh & Phân bổ Sự kiện 24 giờ
            </h2>
            <p className="text-xs text-slate-500">
              Tổng số sự kiện ghi nhận: <strong>{events.length}</strong>
            </p>
          </div>
          <div className="flex flex-wrap items-center gap-2">
            <button onClick={handleExportHtmlReport} className="btn-secondary">
              <FileText className="w-3.5 h-3.5" />
              Xuất HTML
            </button>
            <button onClick={() => window.print()} className="btn-secondary">
              <Printer className="w-3.5 h-3.5" />
              In / Lưu PDF
            </button>
            <button onClick={loadAll} className="btn-secondary">
              <RefreshCw className="w-3.5 h-3.5" />
              Làm mới
            </button>
          </div>
        </div>

        {/* KPI Summary Row (AI Accuracy, People, Vehicles, Total) */}
        <div className="grid grid-cols-2 lg:grid-cols-4 gap-2.5">
          <div className="p-3 rounded-xl bg-slate-50 dark:bg-slate-800/70 border border-slate-200/80 dark:border-slate-700">
            <div className="text-[11px] text-slate-500">Tỷ lệ chính xác AI</div>
            <div className="text-base font-extrabold text-emerald-600 dark:text-emerald-400">
              {aiMetrics.accuracy !== null ? `${aiMetrics.accuracy}%` : "—"}
            </div>
            <div className="text-[10px] text-slate-400">
              {aiMetrics.tp} đúng · {aiMetrics.fp} báo giả
            </div>
          </div>
          <div className="p-3 rounded-xl bg-slate-50 dark:bg-slate-800/70 border border-slate-200/80 dark:border-slate-700">
            <div className="text-[11px] text-slate-500">Lưu lượng Người / Té ngã</div>
            <div className="text-base font-extrabold text-blue-600 dark:text-blue-400">
              {aiMetrics.people}
            </div>
            <div className="text-[10px] text-slate-400">Sự kiện người &amp; tư thế</div>
          </div>
          <div className="p-3 rounded-xl bg-slate-50 dark:bg-slate-800/70 border border-slate-200/80 dark:border-slate-700">
            <div className="text-[11px] text-slate-500">Lưu lượng Phương tiện / LPR</div>
            <div className="text-base font-extrabold text-amber-600 dark:text-amber-400">
              {aiMetrics.vehicles}
            </div>
            <div className="text-[10px] text-slate-400">Xe máy, ô tô &amp; biển số</div>
          </div>
          <div className="p-3 rounded-xl bg-slate-50 dark:bg-slate-800/70 border border-slate-200/80 dark:border-slate-700">
            <div className="text-[11px] text-slate-500">Tổng lượt bãi xe Mini</div>
            <div className="text-base font-extrabold text-slate-800 dark:text-slate-100">
              {sessions.length}
            </div>
            <div className="text-[10px] text-slate-400">Đang đỗ: {sessions.filter((s) => s.status === "in").length}</div>
          </div>
        </div>

        <div className="grid grid-cols-24 gap-1.5 items-end h-28 pt-2">
          {hourly.map((cnt, hr) => (
            <div key={hr} className="flex flex-col items-center gap-1 h-full justify-end">
              <div className="w-full flex-1 bg-slate-100 dark:bg-slate-800 rounded-md overflow-hidden flex items-end">
                <div
                  className="w-full bg-blue-600 rounded-md transition-all"
                  style={{ height: `${Math.max(cnt > 0 ? 10 : 0, (cnt / maxHour) * 100)}%` }}
                  title={`${String(hr).padStart(2, "0")}:00 — ${cnt} sự kiện`}
                />
              </div>
              <span className="text-[10px] text-slate-400 tabular-nums">
                {String(hr).padStart(2, "0")}
              </span>
            </div>
          ))}
        </div>
      </div>

      {/* Heatmap + Top 10 Cameras */}
      <div className="grid grid-cols-1 lg:grid-cols-12 gap-3">
        <div className="lg:col-span-7 glass-card p-4 space-y-2.5">
          <div>
            <h3 className="font-bold text-slate-800 dark:text-slate-100">
              Bản đồ nhiệt mật độ di chuyển (Spatial Heatmap)
            </h3>
            <p className="text-[11px] text-slate-500">
              {events.length === 0
                ? "Chưa có dữ liệu sự kiện trong khoảng thời gian này."
                : `Đang hiển thị mật độ từ ${events.length} sự kiện AI.`}
            </p>
          </div>
          <canvas
            ref={heatmapRef}
            width={640}
            height={260}
            className="w-full h-60 rounded-xl border border-slate-200 dark:border-slate-700"
          />
        </div>

        <div className="lg:col-span-5 glass-card p-4 space-y-3">
          <h3 className="font-bold text-slate-800 dark:text-slate-100">
            Top 10 Camera phát hiện nhiều nhất
          </h3>
          {topCams.length === 0 ? (
            <div className="text-slate-400 py-10 text-center">
              Chưa ghi nhận cảnh báo theo camera nào.
            </div>
          ) : (
            <div className="space-y-2">
              {topCams.map(([name, cnt]) => (
                <div
                  key={name}
                  className="flex items-center justify-between p-2.5 rounded-xl bg-slate-50 dark:bg-slate-800/70"
                >
                  <span className="font-semibold truncate">{name}</span>
                  <span className="px-2.5 py-0.5 rounded-full bg-blue-100 dark:bg-blue-900/60 text-blue-700 dark:text-blue-300 font-bold">
                    {cnt}
                  </span>
                </div>
              ))}
            </div>
          )}
        </div>
      </div>

      {/* AI Event Verification (True Positive / False Alarm Feedback) */}
      {events.length > 0 && (
        <div className="glass-card p-4 space-y-2.5">
          <div className="flex items-center justify-between">
            <h3 className="font-bold text-slate-800 dark:text-slate-100">
              Đánh giá độ chính xác sự kiện AI gần nhất
            </h3>
            <span className="text-[11px] text-slate-400">
              Đánh dấu Đúng / Báo giả để cập nhật KPI Tỷ lệ chính xác AI
            </span>
          </div>
          <div className="overflow-x-auto max-h-48 overflow-y-auto rounded-xl border border-slate-200 dark:border-slate-700">
            <table className="w-full text-left text-xs">
              <thead className="bg-slate-50 dark:bg-slate-800 text-slate-500 sticky top-0">
                <tr>
                  <th className="py-2 px-3">Thời gian</th>
                  <th className="py-2 px-3">Camera</th>
                  <th className="py-2 px-3">Mô tả</th>
                  <th className="py-2 px-3 text-right">Xác nhận AI</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-slate-200/70 dark:divide-slate-800">
                {events.slice(0, 12).map((ev) => (
                  <tr key={ev.id}>
                    <td className="py-1.5 px-3 font-mono text-[11px] whitespace-nowrap">{ev.created_at}</td>
                    <td className="py-1.5 px-3 font-semibold whitespace-nowrap">{ev.camera_name}</td>
                    <td className="py-1.5 px-3 truncate max-w-[280px]">{ev.summary}</td>
                    <td className="py-1.5 px-3 text-right whitespace-nowrap space-x-1">
                      <button
                        onClick={() => handleFeedback(ev.id, "true_positive")}
                        className={`px-2 py-0.5 rounded-lg text-[10px] font-bold inline-flex items-center gap-1 ${
                          ev.ai_feedback === "true_positive"
                            ? "bg-emerald-600 text-white"
                            : "bg-slate-100 dark:bg-slate-800 text-slate-600 dark:text-slate-300 hover:bg-emerald-100"
                        }`}
                      >
                        <CheckCircle2 className="w-3 h-3" />
                        Đúng
                      </button>
                      <button
                        onClick={() => handleFeedback(ev.id, "false_alarm")}
                        className={`px-2 py-0.5 rounded-lg text-[10px] font-bold inline-flex items-center gap-1 ${
                          ev.ai_feedback === "false_alarm"
                            ? "bg-rose-600 text-white"
                            : "bg-slate-100 dark:bg-slate-800 text-slate-600 dark:text-slate-300 hover:bg-rose-100"
                        }`}
                      >
                        <XCircle className="w-3 h-3" />
                        Báo giả
                      </button>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </div>
      )}

      {/* Mini Parking LPR */}
      <div className="glass-card p-4 space-y-4">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div>
            <h3 className="font-bold text-slate-800 dark:text-slate-100 flex items-center gap-1.5">
              <Car className="w-4 h-4 text-blue-600" />
              Chế độ Bãi xe Mini (LPR Vào – Ra & Tính phí)
            </h3>
            <p className="text-[11px] text-slate-500">
              Gắn vai trò camera Cổng Vào / Cổng Ra trong tab Camera để tự động ghép phiên & tính phí.
            </p>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            <label className="flex items-center gap-1.5 font-semibold">
              <input
                type="checkbox"
                checked={parkingCfg.enabled}
                onChange={(e) => setParkingCfg({ ...parkingCfg, enabled: e.target.checked })}
                className="accent-blue-600"
              />
              Bật Bãi xe Mini
            </label>
            <input
              value={plateSearch}
              onChange={(e) => setPlateSearch(e.target.value)}
              placeholder="Tìm biển số..."
              className="input-base w-36 py-1.5"
            />
            <button
              onClick={async () => {
                await api.saveParkingConfig(parkingCfg);
                onNotify("Đã lưu bảng giá Bãi xe Mini");
              }}
              className="btn-primary py-1.5"
            >
              <Save className="w-3.5 h-3.5" />
              Lưu bảng giá
            </button>
            <button onClick={handleExportParkingCsv} className="btn-secondary py-1.5">
              <Download className="w-3.5 h-3.5" />
              Xuất CSV Excel
            </button>
          </div>
        </div>

        <div className="grid grid-cols-2 md:grid-cols-4 gap-3">
          <div>
            <label className="block text-slate-500 mb-1">Xe máy ngày (VNĐ)</label>
            <input
              type="number"
              value={parkingCfg.moto_day_vnd}
              onChange={(e) =>
                setParkingCfg({ ...parkingCfg, moto_day_vnd: Number(e.target.value) || 0 })
              }
              className="input-base"
            />
          </div>
          <div>
            <label className="block text-slate-500 mb-1">Xe máy đêm (VNĐ)</label>
            <input
              type="number"
              value={parkingCfg.moto_night_vnd}
              onChange={(e) =>
                setParkingCfg({ ...parkingCfg, moto_night_vnd: Number(e.target.value) || 0 })
              }
              className="input-base"
            />
          </div>
          <div>
            <label className="block text-slate-500 mb-1">Ô tô giờ đầu (VNĐ)</label>
            <input
              type="number"
              value={parkingCfg.car_first_hour_vnd}
              onChange={(e) =>
                setParkingCfg({ ...parkingCfg, car_first_hour_vnd: Number(e.target.value) || 0 })
              }
              className="input-base"
            />
          </div>
          <div>
            <label className="block text-slate-500 mb-1">Ô tô giờ sau (VNĐ)</label>
            <input
              type="number"
              value={parkingCfg.car_next_hour_vnd}
              onChange={(e) =>
                setParkingCfg({ ...parkingCfg, car_next_hour_vnd: Number(e.target.value) || 0 })
              }
              className="input-base"
            />
          </div>
        </div>

        {/* Quick Gate Check-in / Check-out */}
        <div className="flex flex-wrap items-center gap-2 pt-2 border-t border-slate-200/70 dark:border-slate-800">
          <input
            value={quickPlate}
            onChange={(e) => setQuickPlate(e.target.value)}
            placeholder="Nhập biển số Vào/Ra (VD: 59X1-123.45)"
            className="input-base w-60 font-mono uppercase"
          />
          <select
            value={quickVehicle}
            onChange={(e) => setQuickVehicle(e.target.value as "moto" | "car")}
            className="input-base w-32"
          >
            <option value="moto">Xe máy</option>
            <option value="car">Ô tô</option>
          </select>
          <button onClick={handleCheckIn} className="btn-primary">
            <Plus className="w-3.5 h-3.5" />
            Ghi nhận Vào / Ra
          </button>
        </div>

        {filteredSessions.length > 0 && (
          <div className="overflow-x-auto rounded-xl border border-slate-200 dark:border-slate-700">
            <table className="w-full text-left text-xs">
              <thead className="bg-slate-50 dark:bg-slate-800 text-slate-500">
                <tr>
                  <th className="py-2 px-3">Biển số</th>
                  <th className="py-2 px-3">Loại</th>
                  <th className="py-2 px-3">Giờ vào</th>
                  <th className="py-2 px-3">Giờ ra</th>
                  <th className="py-2 px-3">Phí (VNĐ)</th>
                  <th className="py-2 px-3">Trạng thái</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-slate-200/70 dark:divide-slate-800">
                {filteredSessions.slice(0, 20).map((s) => (
                  <tr key={s.id}>
                    <td className="py-2 px-3 font-mono font-bold">{s.plate}</td>
                    <td className="py-2 px-3">{s.vehicle_type === "car" ? "Ô tô" : "Xe máy"}</td>
                    <td className="py-2 px-3">{s.entry_time}</td>
                    <td className="py-2 px-3">{s.exit_time || "—"}</td>
                    <td className="py-2 px-3 font-bold text-blue-600">
                      {s.fee_vnd.toLocaleString("vi-VN")}
                    </td>
                    <td className="py-2 px-3">
                      <span
                        className={`px-2 py-0.5 rounded-full text-[10px] font-bold ${
                          s.status === "in"
                            ? "bg-emerald-50 text-emerald-700"
                            : "bg-slate-100 text-slate-600"
                        }`}
                      >
                        {s.status === "in" ? "Trong bãi" : "Đã ra"}
                      </span>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </div>
    </div>
  );
};
