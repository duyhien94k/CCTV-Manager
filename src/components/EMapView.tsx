import React, { useEffect, useState } from "react";
import {
  Camera as CameraIcon,
  Network,
  Plus,
  RefreshCw,
  RotateCw,
  Save,
  Trash2,
  Upload,
} from "lucide-react";
import { api } from "../api";
import type { Camera, EMapFloor, NvrDevice, SecurityEvent } from "../types";

interface EMapViewProps {
  cameras: Camera[];
  nvrs: NvrDevice[];
  onNotify: (msg: string) => void;
}

export const EMapView: React.FC<EMapViewProps> = ({ cameras, nvrs, onNotify }) => {
  const [viewMode, setViewMode] = useState<"emap" | "topology">("emap");
  const [floors, setFloors] = useState<EMapFloor[]>([]);
  const [activeId, setActiveId] = useState("");
  const [newFloorName, setNewFloorName] = useState("");
  const [pinCamId, setPinCamId] = useState("");
  const [selectedPinCam, setSelectedPinCam] = useState<string | null>(null);
  const [draggingCam, setDraggingCam] = useState<string | null>(null);

  // LPR / Multi-Camera Trajectory
  const [trajQuery, setTrajQuery] = useState("");
  const [trajEvents, setTrajEvents] = useState<SecurityEvent[]>([]);

  const loadFloors = async () => {
    const list = await api.listEmaps().catch(() => []);
    setFloors(list);
    if (list.length > 0 && !activeId) {
      setActiveId(list[0].id);
    }
  };

  useEffect(() => {
    loadFloors();
  }, []);

  const activeFloor = floors.find((f) => f.id === activeId) || null;

  const handleCreateFloor = async () => {
    const name = newFloorName.trim() || `Mặt bằng tầng ${floors.length + 1}`;
    const saved = await api.saveEmap({
      id: "",
      name,
      image_data: "",
      pins: [],
    });
    setFloors((prev) => [...prev, saved]);
    setActiveId(saved.id);
    setNewFloorName("");
    onNotify(`Đã tạo mặt bằng "${name}"`);
  };

  const handleUploadImage = (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (!file || !activeFloor) return;
    const reader = new FileReader();
    reader.onload = () => {
      const updated = { ...activeFloor, image_data: String(reader.result || "") };
      setFloors((prev) => prev.map((f) => (f.id === updated.id ? updated : f)));
      onNotify("Đã tải ảnh mặt bằng (nhấn Lưu E-Map để ghi xuống SQLite)");
    };
    reader.readAsDataURL(file);
  };

  const handleAttachCam = () => {
    if (!activeFloor || !pinCamId) return;
    if (activeFloor.pins.some((p) => p.camera_id === pinCamId)) {
      onNotify("Camera này đã được gắn trên mặt bằng");
      return;
    }
    const updated: EMapFloor = {
      ...activeFloor,
      pins: [
        ...activeFloor.pins,
        { camera_id: pinCamId, x: 50, y: 50, angle: 0, fov: 70 },
      ],
    };
    setFloors((prev) => prev.map((f) => (f.id === updated.id ? updated : f)));
    setSelectedPinCam(pinCamId);
  };

  const handleSaveFloor = async () => {
    if (!activeFloor) return;
    await api.saveEmap(activeFloor);
    onNotify(`Đã lưu sơ đồ mặt bằng "${activeFloor.name}"`);
  };

  const handleDeleteFloor = async () => {
    if (!activeFloor) return;
    await api.deleteEmap(activeFloor.id);
    const rest = floors.filter((f) => f.id !== activeFloor.id);
    setFloors(rest);
    setActiveId(rest[0]?.id || "");
    onNotify("Đã xóa mặt bằng E-Map");
  };

  const handleBoardMouseMove = (e: React.MouseEvent<HTMLDivElement>) => {
    if (!draggingCam || !activeFloor) return;
    const rect = e.currentTarget.getBoundingClientRect();
    const x = Math.max(3, Math.min(97, ((e.clientX - rect.left) / rect.width) * 100));
    const y = Math.max(4, Math.min(96, ((e.clientY - rect.top) / rect.height) * 100));
    setFloors((prev) =>
      prev.map((f) =>
        f.id === activeFloor.id
          ? {
              ...f,
              pins: f.pins.map((p) => (p.camera_id === draggingCam ? { ...p, x, y } : p)),
            }
          : f
      )
    );
  };

  const rotateSelectedPin = () => {
    if (!activeFloor || !selectedPinCam) return;
    setFloors((prev) =>
      prev.map((f) =>
        f.id === activeFloor.id
          ? {
              ...f,
              pins: f.pins.map((p) =>
                p.camera_id === selectedPinCam ? { ...p, angle: (p.angle + 30) % 360 } : p
              ),
            }
          : f
      )
    );
  };

  const handleBuildTrajectory = async () => {
    const evs = await api.listEvents(trajQuery).catch(() => []);
    setTrajEvents(evs);
    onNotify(`Tìm thấy ${evs.length} điểm di chuyển khớp "${trajQuery || "tất cả"}"`);
  };

  return (
    <div className="h-full flex flex-col gap-3 p-4 overflow-y-auto text-xs">
      {/* Header */}
      <div className="glass-card p-4 flex flex-wrap items-center justify-between gap-2">
        <div>
          <h2 className="text-sm font-bold text-slate-800 dark:text-slate-100">
            Bản đồ E-Map & Sơ đồ Topology
          </h2>
          <p className="text-xs text-slate-500 dark:text-slate-400">
            Bố trí camera theo mặt bằng tòa nhà với góc nhìn FOV trực quan và kiểm tra cây kết nối LAN / VPN / NVR.
          </p>
        </div>
        <div className="flex items-center gap-2">
          <div className="flex p-1 rounded-xl bg-slate-100 dark:bg-slate-800">
            <button
              onClick={() => setViewMode("emap")}
              className={`px-3 py-1.5 rounded-lg text-xs font-semibold ${
                viewMode === "emap"
                  ? "bg-blue-600 text-white"
                  : "text-slate-600 dark:text-slate-300"
              }`}
            >
              Mặt bằng E-Map
            </button>
            <button
              onClick={() => setViewMode("topology")}
              className={`px-3 py-1.5 rounded-lg text-xs font-semibold ${
                viewMode === "topology"
                  ? "bg-blue-600 text-white"
                  : "text-slate-600 dark:text-slate-300"
              }`}
            >
              Cây Topology Thiết bị
            </button>
          </div>
          <button onClick={loadFloors} className="btn-secondary">
            <RefreshCw className="w-3.5 h-3.5" />
            Làm mới
          </button>
        </div>
      </div>

      {viewMode === "emap" ? (
        <>
          {/* Floor controls */}
          <div className="glass-card p-3.5 flex flex-wrap items-center justify-between gap-2">
            <div className="flex flex-wrap items-center gap-2">
              <select
                value={activeId}
                onChange={(e) => setActiveId(e.target.value)}
                className="input-base w-48"
              >
                {floors.length === 0 && <option value="">-- Chưa có sơ đồ mặt bằng --</option>}
                {floors.map((f) => (
                  <option key={f.id} value={f.id}>
                    {f.name}
                  </option>
                ))}
              </select>
              <input
                value={newFloorName}
                onChange={(e) => setNewFloorName(e.target.value)}
                placeholder="Tên mặt bằng (VD: Kho tầng 1)"
                className="input-base w-48"
              />
              <button onClick={handleCreateFloor} className="btn-secondary">
                <Plus className="w-3.5 h-3.5" />
                Tạo mặt bằng mới
              </button>
              <label className="btn-secondary cursor-pointer">
                <Upload className="w-3.5 h-3.5" />
                Tải ảnh mặt bằng
                <input
                  type="file"
                  accept="image/*"
                  onChange={handleUploadImage}
                  className="hidden"
                />
              </label>
            </div>

            <div className="flex flex-wrap items-center gap-2">
              <select
                value={pinCamId}
                onChange={(e) => setPinCamId(e.target.value)}
                className="input-base w-48"
              >
                <option value="">-- Chọn camera để gắn --</option>
                {cameras.map((c) => (
                  <option key={c.id} value={c.id}>
                    {c.name}
                  </option>
                ))}
              </select>
              <button onClick={handleAttachCam} disabled={!activeFloor || !pinCamId} className="btn-secondary">
                + Gắn camera
              </button>
              <button onClick={handleSaveFloor} disabled={!activeFloor} className="btn-primary">
                <Save className="w-3.5 h-3.5" />
                Lưu E-Map
              </button>
              <button onClick={handleDeleteFloor} disabled={!activeFloor} className="btn-danger">
                <Trash2 className="w-3.5 h-3.5" />
                Xóa
              </button>
            </div>
          </div>

          {/* Multi-Camera Trajectory Query */}
          <div className="glass-card p-3 flex flex-wrap items-center gap-2">
            <span className="font-bold text-slate-700 dark:text-slate-200">
              Lộ trình Đa Camera (LPR / Từ khóa):
            </span>
            <input
              value={trajQuery}
              onChange={(e) => setTrajQuery(e.target.value)}
              placeholder="Biển số / Từ khóa (VD: 51F)"
              className="input-base w-56"
            />
            <button onClick={handleBuildTrajectory} className="btn-primary">
              Dựng lộ trình
            </button>
            {trajEvents.length > 0 && (
              <span className="text-blue-600 font-semibold">
                {trajEvents.length} sự kiện khớp
              </span>
            )}
          </div>

          {/* Canvas + Inspector */}
          <div className="grid grid-cols-1 lg:grid-cols-12 gap-3 flex-1 min-h-[420px]">
            <div
              onMouseMove={handleBoardMouseMove}
              onMouseUp={() => setDraggingCam(null)}
              onMouseLeave={() => setDraggingCam(null)}
              className="lg:col-span-9 glass-card relative overflow-hidden bg-slate-200/70 dark:bg-slate-800/80 flex items-center justify-center min-h-[400px]"
            >
              {!activeFloor ? (
                <div className="text-slate-500 text-center px-4">
                  Chưa có sơ đồ E-Map nào. Nhấn <strong>+ Tạo mặt bằng mới</strong> rồi tải ảnh sơ đồ tòa nhà / kho bãi.
                </div>
              ) : (
                <>
                  {activeFloor.image_data ? (
                    <img
                      src={activeFloor.image_data}
                      alt={activeFloor.name}
                      draggable={false}
                      className="w-full h-full object-contain select-none"
                    />
                  ) : (
                    <div className="text-slate-400">
                      Mặt bằng <strong>{activeFloor.name}</strong> · Tải ảnh sơ đồ hoặc kéo thả camera trực tiếp lên khung này.
                    </div>
                  )}

                  {activeFloor.pins.map((pin) => {
                    const cam = cameras.find((c) => c.id === pin.camera_id);
                    const sel = selectedPinCam === pin.camera_id;
                    return (
                      <div
                        key={pin.camera_id}
                        style={{ left: `${pin.x}%`, top: `${pin.y}%` }}
                        onMouseDown={() => {
                          setSelectedPinCam(pin.camera_id);
                          setDraggingCam(pin.camera_id);
                        }}
                        className="absolute -translate-x-1/2 -translate-y-1/2 cursor-move select-none"
                      >
                        {/* FOV Cone */}
                        <div
                          style={{ transform: `rotate(${pin.angle}deg)` }}
                          className="w-16 h-16 -mt-8 -ml-8 absolute left-1/2 top-1/2 pointer-events-none flex items-start justify-center"
                        >
                          <div
                            className="w-12 h-10 bg-blue-500/25 border-t border-blue-500/60"
                            style={{ clipPath: "polygon(50% 100%, 0% 0%, 100% 0%)" }}
                          />
                        </div>
                        <div
                          className={`relative w-8 h-8 rounded-full flex items-center justify-center text-white shadow-md border-2 ${
                            sel
                              ? "bg-blue-600 border-white ring-2 ring-blue-400"
                              : cam?.status === "online"
                              ? "bg-emerald-600 border-white"
                              : "bg-slate-600 border-white"
                          }`}
                        >
                          <CameraIcon className="w-4 h-4" />
                        </div>
                        <div className="mt-1 px-1.5 py-0.5 rounded bg-slate-900/80 text-white text-[10px] font-semibold whitespace-nowrap text-center">
                          {cam?.name || pin.camera_id}
                        </div>
                      </div>
                    );
                  })}
                </>
              )}
            </div>

            <div className="lg:col-span-3 glass-card p-4 space-y-3">
              <h3 className="font-bold text-slate-800 dark:text-slate-100">
                Thuộc tính Camera trên bản đồ
              </h3>
              {!selectedPinCam || !activeFloor ? (
                <p className="text-slate-500 leading-relaxed">
                  Nhấn vào biểu tượng camera trên sơ đồ để xoay góc nhìn FOV, kiểm tra trạng thái hoặc kéo thả đổi vị trí.
                </p>
              ) : (
                (() => {
                  const cam = cameras.find((c) => c.id === selectedPinCam);
                  const pin = activeFloor.pins.find((p) => p.camera_id === selectedPinCam);
                  return (
                    <div className="space-y-3">
                      <div className="p-3 rounded-xl bg-slate-50 dark:bg-slate-800 border border-slate-200 dark:border-slate-700">
                        <div className="font-bold">{cam?.name || selectedPinCam}</div>
                        <div className="text-[11px] text-slate-500">
                          {cam?.ip} · Góc FOV: {pin?.angle ?? 0}°
                        </div>
                      </div>
                      <button onClick={rotateSelectedPin} className="btn-primary w-full">
                        <RotateCw className="w-3.5 h-3.5" />
                        Xoay góc nhìn FOV (+30°)
                      </button>
                      <button
                        onClick={() => {
                          setFloors((prev) =>
                            prev.map((f) =>
                              f.id === activeFloor.id
                                ? {
                                    ...f,
                                    pins: f.pins.filter((p) => p.camera_id !== selectedPinCam),
                                  }
                                : f
                            )
                          );
                          setSelectedPinCam(null);
                        }}
                        className="btn-danger w-full"
                      >
                        Gỡ camera khỏi bản đồ
                      </button>
                    </div>
                  );
                })()
              )}
            </div>
          </div>
        </>
      ) : (
        /* Device Topology Tree */
        <div className="glass-card p-5 space-y-4">
          <h3 className="font-bold text-slate-800 dark:text-slate-100 flex items-center gap-2">
            <Network className="w-4 h-4 text-blue-600" />
            Cây Topology Kết nối Hệ thống (VMS Core → NVR / LAN / VPN)
          </h3>

          <div className="p-4 rounded-2xl bg-slate-50 dark:bg-slate-800/70 border border-slate-200 dark:border-slate-700 space-y-4">
            <div className="inline-flex items-center gap-2 px-3.5 py-2 rounded-xl bg-blue-600 text-white font-bold shadow-sm">
              CCTV Manager Core (Tauri v2 · {cameras.length} kênh)
            </div>

            <div className="pl-6 border-l-2 border-blue-300 dark:border-blue-800 space-y-3">
              {nvrs.map((nvr) => (
                <div
                  key={nvr.id}
                  className="p-3 rounded-xl bg-white dark:bg-slate-900 border border-slate-200 dark:border-slate-700"
                >
                  <div className="font-bold text-slate-800 dark:text-slate-100">
                    NVR: {nvr.name} ({nvr.brand} · {nvr.host})
                  </div>
                  <div className="flex flex-wrap gap-1.5 mt-2">
                    {cameras
                      .filter((c) => c.nvr_id === nvr.id)
                      .map((c) => (
                        <span
                          key={c.id}
                          className="px-2 py-1 rounded-lg bg-slate-100 dark:bg-slate-800 text-[11px]"
                        >
                          {c.name}
                        </span>
                      ))}
                  </div>
                </div>
              ))}

              <div className="p-3 rounded-xl bg-white dark:bg-slate-900 border border-slate-200 dark:border-slate-700">
                <div className="font-bold text-slate-800 dark:text-slate-100 mb-2">
                  Camera IP Độc lập (LAN / ONVIF / VPN)
                </div>
                <div className="flex flex-wrap gap-2">
                  {cameras.filter((c) => !c.nvr_id).length === 0 ? (
                    <span className="text-slate-400">Chưa có camera độc lập nào.</span>
                  ) : (
                    cameras
                      .filter((c) => !c.nvr_id)
                      .map((c) => (
                        <span
                          key={c.id}
                          className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-lg bg-slate-100 dark:bg-slate-800 font-medium"
                        >
                          <span
                            className={`w-2 h-2 rounded-full ${
                              c.status === "online" ? "bg-emerald-500" : "bg-slate-400"
                            }`}
                          />
                          {c.name} ({c.ip})
                        </span>
                      ))
                  )}
                </div>
              </div>
            </div>
          </div>
        </div>
      )}
    </div>
  );
};
