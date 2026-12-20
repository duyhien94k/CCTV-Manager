import React, { useMemo, useState } from "react";
import {
  Activity,
  BookOpen,
  Cable,
  CheckSquare,
  Compass,
  Copy,
  FileText,
  HardDrive,
  Radar,
  Search,
  Wrench,
  X,
  Zap,
} from "lucide-react";
import { api } from "../api";
import type {
  Camera,
  HandoverChecklistItem,
  NvrDevice,
  PingTestResult,
  PoeSwitchDevice,
  PortScanReport,
  SubnetHostHit,
} from "../types";

interface FieldToolsModalProps {
  cameras: Camera[];
  nvrs: NvrDevice[];
  switches: PoeSwitchDevice[];
  onClose: () => void;
  onNotify: (msg: string) => void;
}

type ToolTab = "hdd" | "poe_drop" | "net" | "lens" | "handover" | "cheatsheet";

const DEFAULT_CHECKLIST: HandoverChecklistItem[] = [
  { label: "Bấm đầu mạng RJ45 chuẩn T568B, bọc hộp kỹ thuật & băng keo chống nước ngoài trời", checked: true, note: "" },
  { label: "Kiểm tra nguồn PoE / 12V ổn định cả ban đêm khi bật hồng ngoại / đèn trợ sáng", checked: true, note: "" },
  { label: "Gán IP tĩnh (Static IP) hoặc DHCP Reservation cho toàn bộ Camera, Đầu thu, Switch PoE", checked: true, note: "" },
  { label: "Đồng bộ ngày giờ chuẩn (NTP / GMT+7) cho toàn bộ Camera và Đầu thu", checked: true, note: "" },
  { label: "Đổi mật khẩu mặc định, tắt UPnP không cần thiết, ghi nhận bàn giao tài khoản", checked: true, note: "" },
  { label: "Kiểm tra góc quay, chống ngược sáng (WDR/BLC), sạch bụi ống kính, không bị đèn IR lóa", checked: true, note: "" },
  { label: "Kiểm tra ổ cứng NVR / thẻ nhớ MicroSD nhận đủ dung lượng & chế độ ghi đè vòng lặp", checked: true, note: "" },
  { label: "Test xem lại (Playback) đoạn ghi và trích xuất thử 1 clip MP4", checked: true, note: "" },
  { label: "Cài đặt xem từ xa trên điện thoại (PWA / Cloud / Tailscale VPN) cho khách hàng", checked: true, note: "" },
  { label: "Dán nhãn đánh số dây mạng khớp sơ đồ cổng P1..P48 trên Switch PoE", checked: true, note: "" },
];

const VENDOR_CHEATSHEET = [
  {
    brand: "Hikvision / HiLook",
    ports: "HTTP: 80 · RTSP: 554 · SDK: 8000",
    mainRtsp: "rtsp://user:pass@IP:554/Streaming/Channels/101",
    subRtsp: "rtsp://user:pass@IP:554/Streaming/Channels/102",
    note: "Bắt buộc Activate mật khẩu lần đầu (SADP / Web). Đầu thu cũ cần IE 32-bit ActiveX (WebComponents).",
  },
  {
    brand: "Dahua / KBVision",
    ports: "HTTP: 80 · RTSP: 554 · TCP: 37777",
    mainRtsp: "rtsp://user:pass@IP:554/cam/realmonitor?channel=1&subtype=0",
    subRtsp: "rtsp://user:pass@IP:554/cam/realmonitor?channel=1&subtype=1",
    note: "Mặc định cũ admin/admin hoặc khởi tạo mật khẩu lần đầu. Kênh 2..N đổi channel=N.",
  },
  {
    brand: "IMOU (Wi-Fi / IPC)",
    ports: "HTTP/ONVIF: 80 · RTSP: 554 · TCP: 37777",
    mainRtsp: "rtsp://admin:SafetyCode@IP:554/cam/realmonitor?channel=1&subtype=0",
    subRtsp: "rtsp://admin:SafetyCode@IP:554/cam/realmonitor?channel=1&subtype=1",
    note: "Mật khẩu LAN là Safety Code (8 ký tự in trên tem dưới đáy camera). Hỗ trợ thẻ nhớ qua Dahua NetSDK.",
  },
  {
    brand: "EZVIZ",
    ports: "HTTP: 80 · RTSP: 554 · SDK: 8000",
    mainRtsp: "rtsp://admin:VerifyCode@IP:554/h264_stream",
    subRtsp: "rtsp://admin:VerifyCode@IP:554/Streaming/Channels/102",
    note: "Mật khẩu là Verification Code (6 chữ in trên tem). Cần tắt 'Image Encryption' trong app EZVIZ để mở RTSP LAN.",
  },
  {
    brand: "XMeye / iCSee / DVRIP",
    ports: "HTTP: 80 · RTSP: 554 · DVRIP: 34567",
    mainRtsp: "rtsp://IP:554/user=admin&password=&channel=1&stream=0.sdp?",
    subRtsp: "rtsp://IP:554/user=admin&password=&channel=1&stream=1.sdp?",
    note: "Mặc định admin / (trống). Hỗ trợ tốt nhất qua giao thức DVRIP cổng 34567 trên go2rtc.",
  },
  {
    brand: "TP-Link Tapo / VIGI",
    ports: "RTSP: 554 · ONVIF: 2020",
    mainRtsp: "rtsp://user:pass@IP:554/stream1",
    subRtsp: "rtsp://user:pass@IP:554/stream2",
    note: "Bật 'Camera Account' trong app Tapo → Advanced Settings để tạo tài khoản RTSP/ONVIF cục bộ.",
  },
  {
    brand: "UNV (Uniview) / Tiandy",
    ports: "HTTP: 80 · RTSP: 554 · SDK: 3000/8000",
    mainRtsp: "rtsp://user:pass@IP:554/media/video1",
    subRtsp: "rtsp://user:pass@IP:554/media/video2",
    note: "UNV mặc định cũ admin/123456. Hỗ trợ tốt ONVIF Profile S/T.",
  },
  {
    brand: "Switch PoE (Ruijie / TP-Link / Hik)",
    ports: "HTTP: 80 · HTTPS: 443 · SSH: 22",
    mainRtsp: "Ruijie: 10.44.77.254 · TP-Link: 192.168.0.1",
    subRtsp: "Hikvision Switch: 192.168.1.64 (SADP) · Dahua: 192.168.1.110",
    note: "Nên tách VLAN Camera riêng, đặt giới hạn công suất PoE dưới 80% tổng công suất định mức Switch.",
  },
];

// Bitrate table (Mbps per camera at 20-25fps typical indoor/outdoor motion)
const BASE_BITRATE_H264: Record<string, number> = {
  "1080p": 3.0,
  "3mp": 4.0,
  "4mp": 5.0,
  "5mp": 6.2,
  "8mp": 9.5,
};

const CODEC_FACTOR: Record<string, number> = {
  h264: 1.0,
  h265: 0.58,
  "h265+": 0.36,
};

export const FieldToolsModal: React.FC<FieldToolsModalProps> = ({
  cameras,
  nvrs,
  switches,
  onClose,
  onNotify,
}) => {
  const [tab, setTab] = useState<ToolTab>("hdd");

  // 1. HDD & Bandwidth Calculator
  const [camCount, setCamCount] = useState(Math.max(cameras.length, 8));
  const [resolution, setResolution] = useState("4mp");
  const [codec, setCodec] = useState("h265");
  const [fps, setFps] = useState(20);
  const [hoursPerDay, setHoursPerDay] = useState(24);
  const [days, setDays] = useState(30);

  const hddCalc = useMemo(() => {
    const base = BASE_BITRATE_H264[resolution] ?? 4.0;
    const cf = CODEC_FACTOR[codec] ?? 0.58;
    const fpsFactor = Math.max(0.4, fps / 25);
    const bitratePerCam = Math.max(0.5, Number((base * cf * fpsFactor).toFixed(2)));
    const totalBandwidthMbps = Number((bitratePerCam * camCount).toFixed(1));
    // 1 Mbps = 0.125 MB/s = 450 MB/hour
    const gbPerDay = (totalBandwidthMbps * 450 * hoursPerDay) / 1024;
    const totalGb = gbPerDay * days;
    // Account for ~9% filesystem overhead (1 TB marketed = 0.91 TiB usable)
    const recommendedTb = (totalGb / 1024) / 0.91;
    const suggestedDrive =
      recommendedTb <= 1
        ? "1 x 1TB (WD Purple / Seagate SkyHawk)"
        : recommendedTb <= 2
        ? "1 x 2TB (WD Purple / Seagate SkyHawk)"
        : recommendedTb <= 4
        ? "1 x 4TB (WD Purple / Seagate SkyHawk)"
        : recommendedTb <= 6
        ? "1 x 6TB hoặc 2 x 4TB"
        : recommendedTb <= 8
        ? "1 x 8TB hoặc 2 x 4TB"
        : recommendedTb <= 12
        ? "2 x 6TB hoặc 2 x 8TB"
        : `${Math.ceil(recommendedTb / 8)} x 8TB (khuyên dùng đầu thu 2–4 khay ổ cứng)`;
    const uplinkAdvice =
      totalBandwidthMbps > 80
        ? "Bắt buộc dùng cổng Uplink Gigabit (1000Mbps) về NVR!"
        : "Cổng Fast Ethernet 100Mbps đủ, nhưng khuyên dùng Uplink 1000Mbps.";
    return {
      bitratePerCam,
      totalBandwidthMbps,
      gbPerDay: Number(gbPerDay.toFixed(1)),
      totalTb: Number((totalGb / 1024).toFixed(2)),
      recommendedTb: Number(recommendedTb.toFixed(2)),
      suggestedDrive,
      uplinkAdvice,
    };
  }, [camCount, resolution, codec, fps, hoursPerDay, days]);

  // 2. PoE Budget & Voltage Drop Calculator
  const [poeStdCount, setPoeStdCount] = useState(6);
  const [poeIrCount, setPoeIrCount] = useState(2);
  const [poePtzCount, setPoePtzCount] = useState(0);

  const [cableVolt, setCableVolt] = useState<12 | 48>(12);
  const [cableLengthM, setCableLengthM] = useState(45);
  const [deviceWatts, setDeviceWatts] = useState(10);
  const [cableType, setCableType] = useState("cat5e_cu");

  const poeCalc = useMemo(() => {
    const rawW = poeStdCount * 6.5 + poeIrCount * 12.5 + poePtzCount * 24;
    const safeW = Math.ceil(rawW * 1.25);
    const totalCams = poeStdCount + poeIrCount + poePtzCount;
    const swSuggest =
      safeW <= 60
        ? "Switch PoE 60W–65W (4–8 cổng)"
        : safeW <= 120
        ? "Switch PoE 120W–130W (8–16 cổng)"
        : safeW <= 250
        ? "Switch PoE 250W (16–24 cổng)"
        : `Switch PoE ${Math.ceil(safeW / 100) * 100}W trở lên (hoặc chia 2 Switch PoE)`;
    return { rawW: Math.round(rawW), safeW, totalCams, swSuggest };
  }, [poeStdCount, poeIrCount, poePtzCount]);

  const dropCalc = useMemo(() => {
    // Loop resistance (Ohm per meter for round-trip = 2x single conductor)
    const ohmPerMeterMap: Record<string, number> = {
      cat6_cu: 0.145, // 23 AWG pure copper (1 pair)
      cat5e_cu: 0.188, // 24 AWG pure copper
      cat5e_cca: 0.31, // CCA aluminum coated copper
      dc_2x05: 0.072, // Dây điện đôi Cadivi 2x0.5mm² đồng
      dc_2x075: 0.048, // Dây điện đôi 2x0.75mm² đồng
    };
    const rLoop = (ohmPerMeterMap[cableType] ?? 0.188) * cableLengthM;
    const currentA = deviceWatts / cableVolt;
    const dropV = currentA * rLoop;
    const endV = Math.max(0, cableVolt - dropV);
    const dropPct = (dropV / cableVolt) * 100;
    const minSafeV = cableVolt === 12 ? 10.6 : 37.0;
    const ok = endV >= minSafeV && (cableVolt === 12 || cableLengthM <= 100);
    let advice = "Đạt chuẩn — Camera hoạt động ổn định cả khi bật hồng ngoại ban đêm.";
    if (cableVolt === 48 && cableLengthM > 100) {
      advice = "Vượt quá chuẩn Ethernet 100m! Cần dùng Switch PoE chế độ Extend (250m/10Mbps) hoặc Bộ lặp PoE Extender.";
    } else if (!ok) {
      advice =
        cableVolt === 12
          ? "NGUY HIỂM SỤT ÁP (<10.6V)! Camera sẽ tự tắt hồng ngoại hoặc reboot liên tục ban đêm. Hãy đổi dây đồng to hơn (2x0.75) hoặc dùng nguồn 12V tại chỗ / chuyển sang PoE 48V."
          : "Sụt áp cao trên cáp CCA! Hãy chuyển sang cáp mạng đồng nguyên chất Cat5e/Cat6 (Pure Copper).";
    }
    return {
      currentA: Number(currentA.toFixed(2)),
      dropV: Number(dropV.toFixed(2)),
      endV: Number(endV.toFixed(2)),
      dropPct: Number(dropPct.toFixed(1)),
      ok,
      advice,
    };
  }, [cableVolt, cableLengthM, deviceWatts, cableType]);

  // 3. Network Diagnostics (Port Scan + Subnet Scan + Ping)
  const defaultIp = cameras[0]?.ip || nvrs[0]?.host || "192.168.1.1";
  const defaultPrefix = defaultIp.split(".").slice(0, 3).join(".") || "192.168.1";

  const [targetIp, setTargetIp] = useState(defaultIp);
  const [portReport, setPortReport] = useState<PortScanReport | null>(null);
  const [portBusy, setPortBusy] = useState(false);

  const [pingCount, setPingCount] = useState(6);
  const [pingReport, setPingReport] = useState<PingTestResult | null>(null);
  const [pingBusy, setPingBusy] = useState(false);

  const [subnetPrefix, setSubnetPrefix] = useState(defaultPrefix);
  const [subnetStart, setSubnetStart] = useState(1);
  const [subnetEnd, setSubnetEnd] = useState(254);
  const [subnetHits, setSubnetHits] = useState<SubnetHostHit[]>([]);
  const [subnetBusy, setSubnetBusy] = useState(false);

  const runPortScan = async () => {
    setPortBusy(true);
    try {
      const rep = await api.fieldScanCctvPorts(targetIp);
      setPortReport(rep);
      onNotify(`Quét cổng ${rep.host}: ${rep.open_count} cổng đang mở (${rep.guessed_vendor})`);
    } catch (e) {
      onNotify(`Lỗi quét cổng: ${e}`);
    } finally {
      setPortBusy(false);
    }
  };

  const runPingTest = async () => {
    setPingBusy(true);
    try {
      const rep = await api.fieldPingHost(targetIp, pingCount);
      setPingReport(rep);
      onNotify(`Ping ${rep.host}: TB ${rep.avg_ms}ms · Rớt ${rep.loss_percent.toFixed(0)}%`);
    } catch (e) {
      onNotify(`Lỗi đo Ping: ${e}`);
    } finally {
      setPingBusy(false);
    }
  };

  const runSubnetScan = async () => {
    setSubnetBusy(true);
    try {
      const hits = await api.fieldScanIpRange(subnetPrefix, subnetStart, subnetEnd);
      setSubnetHits(hits);
      onNotify(`Quét dải ${subnetPrefix}.${subnetStart}-${subnetEnd}: tìm thấy ${hits.length} thiết bị.`);
    } catch (e) {
      onNotify(`Lỗi quét dải IP: ${e}`);
    } finally {
      setSubnetBusy(false);
    }
  };

  // 4. Lens FOV & DORI Calculator
  const [focalMm, setFocalMm] = useState(3.6);
  const [sensorSize, setSensorSize] = useState<"1/2.8" | "1/3" | "1/1.8">("1/2.8");
  const [lensResW, setLensResW] = useState(2560); // 4MP default
  const [targetDistM, setTargetDistM] = useState(10);

  const lensCalc = useMemo(() => {
    const sensorW = sensorSize === "1/1.8" ? 7.18 : sensorSize === "1/2.8" ? 5.37 : 4.8;
    const sensorH = sensorSize === "1/1.8" ? 5.32 : sensorSize === "1/2.8" ? 3.02 : 3.6;
    const hFovRad = 2 * Math.atan(sensorW / (2 * focalMm));
    const vFovRad = 2 * Math.atan(sensorH / (2 * focalMm));
    const hFovDeg = (hFovRad * 180) / Math.PI;
    const vFovDeg = (vFovRad * 180) / Math.PI;
    const sceneWidthM = 2 * targetDistM * Math.tan(hFovRad / 2);
    const ppmAtDist = sceneWidthM > 0 ? lensResW / sceneWidthM : 0;
    // IEC 62676-4 DORI standards: Detect 25 ppm, Observe 62.5 ppm, Recognize 125 ppm, Identify 250 ppm
    const distForPpm = (ppm: number) =>
      Number(((lensResW / ppm) / (2 * Math.tan(hFovRad / 2))).toFixed(1));
    return {
      hFovDeg: Number(hFovDeg.toFixed(1)),
      vFovDeg: Number(vFovDeg.toFixed(1)),
      sceneWidthM: Number(sceneWidthM.toFixed(1)),
      ppmAtDist: Math.round(ppmAtDist),
      detectM: distForPpm(25),
      observeM: distForPpm(62.5),
      recognizeM: distForPpm(125),
      identifyM: distForPpm(250),
    };
  }, [focalMm, sensorSize, lensResW, targetDistM]);

  // 5. Site Handover Report
  const [siteName, setSiteName] = useState("");
  const [customerName, setCustomerName] = useState("");
  const [customerPhone, setCustomerPhone] = useState("");
  const [address, setAddress] = useState("");
  const [techName, setTechName] = useState("");
  const [techPhone, setTechPhone] = useState("");
  const [warrantyMonths, setWarrantyMonths] = useState(24);
  const [handoverNotes, setHandoverNotes] = useState("");
  const [checklist, setChecklist] = useState<HandoverChecklistItem[]>(DEFAULT_CHECKLIST);
  const [exporting, setExporting] = useState(false);

  const handleExportHandover = async () => {
    setExporting(true);
    try {
      const path = await api.fieldExportHandover({
        site_name: siteName,
        customer_name: customerName,
        customer_phone: customerPhone,
        address,
        technician_name: techName,
        technician_phone: techPhone,
        warranty_months: warrantyMonths,
        notes: handoverNotes,
        checklist,
      });
      onNotify(`Đã xuất & mở Biên bản Bàn giao (bấm In / Lưu PDF): ${path}`);
    } catch (e) {
      onNotify(`Lỗi xuất biên bản: ${e}`);
    } finally {
      setExporting(false);
    }
  };

  const copyText = (text: string) => {
    navigator.clipboard?.writeText(text).catch(() => {});
    onNotify("Đã sao chép vào clipboard!");
  };

  return (
    <div className="fixed inset-0 z-40 bg-slate-950/55 backdrop-blur-sm flex items-center justify-center p-4">
      <div className="w-full max-w-5xl max-h-[90vh] rounded-2xl bg-white dark:bg-slate-900 border border-slate-200 dark:border-slate-700 shadow-2xl flex flex-col overflow-hidden">
        {/* Header */}
        <div className="px-5 py-3.5 border-b border-slate-200 dark:border-slate-800 flex flex-wrap items-center justify-between gap-2 bg-slate-50/85 dark:bg-slate-900">
          <div className="font-bold text-sm text-slate-800 dark:text-slate-100 flex items-center gap-2">
            <Wrench className="w-4 h-4 text-amber-500" />
            Bộ Công cụ Kỹ thuật viên Thi công Công trình
          </div>
          <button
            onClick={onClose}
            className="p-1.5 rounded-xl hover:bg-slate-200/70 dark:hover:bg-slate-800 text-slate-500"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        {/* Sub-Tabs */}
        <div className="px-5 py-2.5 border-b border-slate-200/80 dark:border-slate-800 flex flex-wrap gap-1.5 bg-white dark:bg-slate-900/80 text-xs font-semibold">
          {[
            { id: "hdd" as ToolTab, label: "Ổ cứng & Băng thông", icon: HardDrive },
            { id: "poe_drop" as ToolTab, label: "PoE & Sụt áp cáp", icon: Cable },
            { id: "net" as ToolTab, label: "Quét cổng & Ping", icon: Radar },
            { id: "lens" as ToolTab, label: "Ống kính & DORI", icon: Compass },
            { id: "handover" as ToolTab, label: "Biên bản Bàn giao", icon: FileText },
            { id: "cheatsheet" as ToolTab, label: "Sổ tay Hãng (RTSP)", icon: BookOpen },
          ].map((t) => {
            const Icon = t.icon;
            return (
              <button
                key={t.id}
                onClick={() => setTab(t.id)}
                className={`px-3 py-1.5 rounded-xl flex items-center gap-1.5 transition ${
                  tab === t.id
                    ? "bg-blue-600 text-white shadow-sm"
                    : "bg-slate-100 dark:bg-slate-800 text-slate-600 dark:text-slate-300 hover:bg-slate-200 dark:hover:bg-slate-700"
                }`}
              >
                <Icon className="w-3.5 h-3.5" />
                {t.label}
              </button>
            );
          })}
        </div>

        {/* Body */}
        <div className="p-5 overflow-y-auto flex-1 text-xs">
          {/* TAB 1: HDD & BANDWIDTH */}
          {tab === "hdd" && (
            <div className="grid grid-cols-1 lg:grid-cols-2 gap-5">
              <div className="space-y-3.5 p-4 rounded-xl border border-slate-200 dark:border-slate-700 bg-slate-50/60 dark:bg-slate-800/50">
                <div className="font-bold text-slate-800 dark:text-slate-100">
                  Thông số hệ thống dự kiến
                </div>
                <div className="grid grid-cols-2 gap-3">
                  <label className="space-y-1">
                    <span className="font-semibold text-slate-600 dark:text-slate-300">Số lượng Camera</span>
                    <input
                      type="number"
                      min={1}
                      max={256}
                      value={camCount}
                      onChange={(e) => setCamCount(Math.max(1, Number(e.target.value) || 1))}
                      className="input-field w-full"
                    />
                  </label>
                  <label className="space-y-1">
                    <span className="font-semibold text-slate-600 dark:text-slate-300">Độ phân giải</span>
                    <select
                      value={resolution}
                      onChange={(e) => setResolution(e.target.value)}
                      className="input-field w-full"
                    >
                      <option value="1080p">2MP (Full HD 1080p)</option>
                      <option value="3mp">3MP (2K)</option>
                      <option value="4mp">4MP (2K+ / QHD)</option>
                      <option value="5mp">5MP</option>
                      <option value="8mp">8MP (4K UHD)</option>
                    </select>
                  </label>
                  <label className="space-y-1">
                    <span className="font-semibold text-slate-600 dark:text-slate-300">Chuẩn nén video</span>
                    <select
                      value={codec}
                      onChange={(e) => setCodec(e.target.value)}
                      className="input-field w-full"
                    >
                      <option value="h265+">H.265+ / Smart Codec (Tiết kiệm nhất)</option>
                      <option value="h265">H.265 (HEVC — Tiêu chuẩn)</option>
                      <option value="h264">H.264 (Camera đời cũ)</option>
                    </select>
                  </label>
                  <label className="space-y-1">
                    <span className="font-semibold text-slate-600 dark:text-slate-300">Khung hình (FPS)</span>
                    <select
                      value={fps}
                      onChange={(e) => setFps(Number(e.target.value))}
                      className="input-field w-full"
                    >
                      {[12, 15, 20, 25, 30].map((v) => (
                        <option key={v} value={v}>
                          {v} fps
                        </option>
                      ))}
                    </select>
                  </label>
                  <label className="space-y-1">
                    <span className="font-semibold text-slate-600 dark:text-slate-300">Giờ ghi / ngày</span>
                    <select
                      value={hoursPerDay}
                      onChange={(e) => setHoursPerDay(Number(e.target.value))}
                      className="input-field w-full"
                    >
                      <option value={24}>24 giờ/ngày (Ghi liên tục 24/7)</option>
                      <option value={14}>14 giờ/ngày (Chuyển động nhiều)</option>
                      <option value={8}>8 giờ/ngày (Chuyển động ít / ban đêm)</option>
                    </select>
                  </label>
                  <label className="space-y-1">
                    <span className="font-semibold text-slate-600 dark:text-slate-300">Số ngày lưu trữ</span>
                    <input
                      type="number"
                      min={1}
                      max={365}
                      value={days}
                      onChange={(e) => setDays(Math.max(1, Number(e.target.value) || 7))}
                      className="input-field w-full"
                    />
                  </label>
                </div>
              </div>

              <div className="space-y-3 p-4 rounded-xl border border-blue-200/80 dark:border-blue-800/60 bg-blue-50/50 dark:bg-blue-950/30">
                <div className="font-bold text-blue-900 dark:text-blue-200">
                  Kết quả tư vấn vật tư công trình
                </div>
                <div className="grid grid-cols-2 gap-3">
                  <div className="p-3 rounded-xl bg-white dark:bg-slate-800 border border-slate-200/80 dark:border-slate-700">
                    <div className="text-[11px] text-slate-500">Tổng dung lượng cần ({days} ngày)</div>
                    <div className="text-xl font-extrabold text-blue-600 dark:text-blue-400 mt-0.5">
                      {hddCalc.recommendedTb} TB
                    </div>
                    <div className="text-[10.5px] text-slate-500">
                      ({hddCalc.gbPerDay} GB/ngày · thực ghi {hddCalc.totalTb} TB)
                    </div>
                  </div>
                  <div className="p-3 rounded-xl bg-white dark:bg-slate-800 border border-slate-200/80 dark:border-slate-700">
                    <div className="text-[11px] text-slate-500">Tổng băng thông mạng</div>
                    <div className="text-xl font-extrabold text-emerald-600 dark:text-emerald-400 mt-0.5">
                      {hddCalc.totalBandwidthMbps} Mbps
                    </div>
                    <div className="text-[10.5px] text-slate-500">
                      (~{hddCalc.bitratePerCam} Mbps / camera)
                    </div>
                  </div>
                </div>
                <div className="p-3 rounded-xl bg-white dark:bg-slate-800 border border-slate-200/80 dark:border-slate-700 space-y-1">
                  <div className="font-bold text-slate-800 dark:text-slate-100">
                    Gợi ý chọn ổ cứng: <span className="text-blue-600 dark:text-blue-300">{hddCalc.suggestedDrive}</span>
                  </div>
                  <div className="text-[11px] text-slate-600 dark:text-slate-300">
                    Hạ tầng mạng: {hddCalc.uplinkAdvice}
                  </div>
                </div>
              </div>
            </div>
          )}

          {/* TAB 2: PoE BUDGET & CABLE VOLTAGE DROP */}
          {tab === "poe_drop" && (
            <div className="grid grid-cols-1 lg:grid-cols-2 gap-5">
              {/* Left: PoE Switch Budget */}
              <div className="p-4 rounded-xl border border-slate-200 dark:border-slate-700 bg-slate-50/60 dark:bg-slate-800/50 space-y-3">
                <div className="font-bold text-slate-800 dark:text-slate-100 flex items-center gap-1.5">
                  <Zap className="w-4 h-4 text-emerald-500" />
                  1. Tính công suất Switch PoE (tránh sập nguồn ban đêm)
                </div>
                <div className="grid grid-cols-3 gap-2.5">
                  <label className="space-y-1">
                    <span className="font-semibold text-slate-600 dark:text-slate-300">Cam thường (6.5W)</span>
                    <input
                      type="number"
                      min={0}
                      value={poeStdCount}
                      onChange={(e) => setPoeStdCount(Math.max(0, Number(e.target.value) || 0))}
                      className="input-field w-full"
                    />
                  </label>
                  <label className="space-y-1">
                    <span className="font-semibold text-slate-600 dark:text-slate-300">Full-Color/IR xa (12.5W)</span>
                    <input
                      type="number"
                      min={0}
                      value={poeIrCount}
                      onChange={(e) => setPoeIrCount(Math.max(0, Number(e.target.value) || 0))}
                      className="input-field w-full"
                    />
                  </label>
                  <label className="space-y-1">
                    <span className="font-semibold text-slate-600 dark:text-slate-300">PTZ PoE+ (24W)</span>
                    <input
                      type="number"
                      min={0}
                      value={poePtzCount}
                      onChange={(e) => setPoePtzCount(Math.max(0, Number(e.target.value) || 0))}
                      className="input-field w-full"
                    />
                  </label>
                </div>
                <div className="p-3 rounded-xl bg-white dark:bg-slate-900 border border-slate-200 dark:border-slate-700 space-y-1">
                  <div>
                    Tổng tải tối đa ({poeCalc.totalCams} cam bật đèn ban đêm):{" "}
                    <b className="text-emerald-600 dark:text-emerald-400">{poeCalc.rawW} W</b>
                  </div>
                  <div>
                    Công suất Switch an toàn (+25% dự phòng):{" "}
                    <b className="text-blue-600 dark:text-blue-400">{poeCalc.safeW} W</b>
                  </div>
                  <div className="text-[11px] font-semibold text-slate-700 dark:text-slate-200 pt-1">
                    Khuyến nghị: {poeCalc.swSuggest}
                  </div>
                </div>
              </div>

              {/* Right: Cable Voltage Drop */}
              <div className="p-4 rounded-xl border border-slate-200 dark:border-slate-700 bg-slate-50/60 dark:bg-slate-800/50 space-y-3">
                <div className="font-bold text-slate-800 dark:text-slate-100 flex items-center gap-1.5">
                  <Cable className="w-4 h-4 text-amber-500" />
                  2. Tính sụt áp dây nguồn 12V DC / Cáp PoE 48V
                </div>
                <div className="grid grid-cols-2 gap-2.5">
                  <label className="space-y-1">
                    <span className="font-semibold text-slate-600 dark:text-slate-300">Loại nguồn</span>
                    <select
                      value={cableVolt}
                      onChange={(e) => setCableVolt(Number(e.target.value) as 12 | 48)}
                      className="input-field w-full"
                    >
                      <option value={12}>Nguồn DC 12V (Adapter / Nguồn tổng)</option>
                      <option value={48}>Nguồn PoE 48V (IEEE 802.3af/at)</option>
                    </select>
                  </label>
                  <label className="space-y-1">
                    <span className="font-semibold text-slate-600 dark:text-slate-300">Chiều dài dây (mét)</span>
                    <input
                      type="number"
                      min={1}
                      max={300}
                      value={cableLengthM}
                      onChange={(e) => setCableLengthM(Math.max(1, Number(e.target.value) || 1))}
                      className="input-field w-full"
                    />
                  </label>
                  <label className="space-y-1">
                    <span className="font-semibold text-slate-600 dark:text-slate-300">Loại cáp / tiết diện</span>
                    <select
                      value={cableType}
                      onChange={(e) => setCableType(e.target.value)}
                      className="input-field w-full"
                    >
                      <option value="cat6_cu">Cáp mạng Cat6 Đồng nguyên chất (23 AWG)</option>
                      <option value="cat5e_cu">Cáp mạng Cat5e Đồng nguyên chất (24 AWG)</option>
                      <option value="cat5e_cca">Cáp mạng giá rẻ nhôm mạ đồng (CCA)</option>
                      <option value="dc_2x05">Dây nguồn đôi đồng 2x0.5 mm²</option>
                      <option value="dc_2x075">Dây nguồn đôi đồng 2x0.75 mm²</option>
                    </select>
                  </label>
                  <label className="space-y-1">
                    <span className="font-semibold text-slate-600 dark:text-slate-300">Công suất Camera (W)</span>
                    <input
                      type="number"
                      min={2}
                      max={60}
                      value={deviceWatts}
                      onChange={(e) => setDeviceWatts(Math.max(2, Number(e.target.value) || 8))}
                      className="input-field w-full"
                    />
                  </label>
                </div>
                <div
                  className={`p-3 rounded-xl border ${
                    dropCalc.ok
                      ? "bg-emerald-50 dark:bg-emerald-950/40 border-emerald-300 dark:border-emerald-700 text-emerald-900 dark:text-emerald-200"
                      : "bg-rose-50 dark:bg-rose-950/40 border-rose-300 dark:border-rose-700 text-rose-900 dark:text-rose-200"
                  }`}
                >
                  <div className="flex items-center justify-between font-bold">
                    <span>Điện áp cuối dây: {dropCalc.endV} V</span>
                    <span>
                      Sụt áp: -{dropCalc.dropV} V ({dropCalc.dropPct}%) · Dòng {dropCalc.currentA}A
                    </span>
                  </div>
                  <div className="text-[11px] mt-1">{dropCalc.advice}</div>
                </div>
              </div>
            </div>
          )}

          {/* TAB 3: PORT SCAN, SUBNET SCAN & PING */}
          {tab === "net" && (
            <div className="space-y-4">
              {/* Target IP Port Scan + Ping */}
              <div className="p-4 rounded-xl border border-slate-200 dark:border-slate-700 bg-slate-50/60 dark:bg-slate-800/50 space-y-3">
                <div className="flex flex-wrap items-center gap-2">
                  <span className="font-bold text-slate-800 dark:text-slate-100">IP / Host kiểm tra:</span>
                  <input
                    value={targetIp}
                    onChange={(e) => setTargetIp(e.target.value)}
                    className="input-field font-mono w-44"
                    placeholder="192.168.1.64"
                  />
                  {cameras.length > 0 && (
                    <select
                      value=""
                      onChange={(e) => e.target.value && setTargetIp(e.target.value)}
                      className="input-field w-44"
                    >
                      <option value="">-- Chọn IP thiết bị --</option>
                      {cameras.map((c) => (
                        <option key={c.id} value={c.ip}>
                          Cam: {c.name} ({c.ip})
                        </option>
                      ))}
                      {nvrs.map((n) => (
                        <option key={n.id} value={n.host}>
                          NVR: {n.name} ({n.host})
                        </option>
                      ))}
                      {switches.map((s) => (
                        <option key={s.id} value={s.ip}>
                          PoE: {s.name} ({s.ip})
                        </option>
                      ))}
                    </select>
                  )}
                  <button onClick={runPortScan} disabled={portBusy} className="btn-primary !py-1.5 text-xs">
                    <Radar className={`w-3.5 h-3.5 ${portBusy ? "animate-spin" : ""}`} />
                    {portBusy ? "Đang quét 11 cổng..." : "Quét cổng CCTV"}
                  </button>
                  <div className="flex items-center gap-1.5">
                    <select
                      value={pingCount}
                      onChange={(e) => setPingCount(Number(e.target.value))}
                      className="input-field !py-1.5 w-24"
                    >
                      <option value={4}>4 gói</option>
                      <option value={6}>6 gói</option>
                      <option value={10}>10 gói</option>
                      <option value={20}>20 gói</option>
                    </select>
                    <button onClick={runPingTest} disabled={pingBusy} className="btn-secondary !py-1.5 text-xs">
                      <Activity className={`w-3.5 h-3.5 ${pingBusy ? "animate-pulse" : ""}`} />
                      {pingBusy ? "Đang Ping..." : "Đo Ping / Rớt gói"}
                    </button>
                  </div>
                </div>

                <div className="grid grid-cols-1 lg:grid-cols-2 gap-3">
                  {/* Port Scan Results */}
                  {portReport && (
                    <div className="p-3 rounded-xl bg-white dark:bg-slate-900 border border-slate-200 dark:border-slate-700 space-y-2">
                      <div className="flex items-center justify-between font-bold">
                        <span>Cổng trên {portReport.host} ({portReport.open_count} mở)</span>
                        <span className="text-[11px] text-blue-600 dark:text-blue-400">
                          {portReport.guessed_vendor}
                        </span>
                      </div>
                      <div className="grid grid-cols-2 gap-1.5">
                        {portReport.ports.map((p) => (
                          <div
                            key={p.port}
                            className={`px-2 py-1 rounded-lg border flex items-center justify-between text-[11px] ${
                              p.open
                                ? "bg-emerald-50 dark:bg-emerald-950/40 border-emerald-300 dark:border-emerald-700 text-emerald-800 dark:text-emerald-200 font-semibold"
                                : "bg-slate-50 dark:bg-slate-800/40 border-slate-200/70 dark:border-slate-700/60 text-slate-400"
                            }`}
                          >
                            <span>
                              :{p.port} {p.service}
                            </span>
                            <span>{p.open ? `${p.latency_ms}ms` : "Đóng"}</span>
                          </div>
                        ))}
                      </div>
                    </div>
                  )}

                  {/* Ping Results */}
                  {pingReport && (
                    <div className="p-3 rounded-xl bg-white dark:bg-slate-900 border border-slate-200 dark:border-slate-700 space-y-2">
                      <div className="flex items-center justify-between font-bold">
                        <span>
                          {pingReport.method} → {pingReport.host}
                        </span>
                        <span
                          className={`text-[11px] px-2 py-0.5 rounded-full ${
                            pingReport.received === 0 || pingReport.loss_percent > 5
                              ? "bg-rose-100 dark:bg-rose-950 text-rose-700 dark:text-rose-300"
                              : "bg-emerald-100 dark:bg-emerald-950 text-emerald-700 dark:text-emerald-300"
                          }`}
                        >
                          {pingReport.quality}
                        </span>
                      </div>
                      <div className="grid grid-cols-4 gap-2 text-center">
                        <div className="p-1.5 rounded-lg bg-slate-100 dark:bg-slate-800">
                          <div className="text-[10px] text-slate-500">Nhận/Gửi</div>
                          <div className="font-bold">
                            {pingReport.received}/{pingReport.sent}
                          </div>
                        </div>
                        <div className="p-1.5 rounded-lg bg-slate-100 dark:bg-slate-800">
                          <div className="text-[10px] text-slate-500">Rớt gói</div>
                          <div className="font-bold">{pingReport.loss_percent.toFixed(0)}%</div>
                        </div>
                        <div className="p-1.5 rounded-lg bg-slate-100 dark:bg-slate-800">
                          <div className="text-[10px] text-slate-500">TB (Avg)</div>
                          <div className="font-bold">{pingReport.avg_ms} ms</div>
                        </div>
                        <div className="p-1.5 rounded-lg bg-slate-100 dark:bg-slate-800">
                          <div className="text-[10px] text-slate-500">Min / Max</div>
                          <div className="font-bold">
                            {pingReport.min_ms}/{pingReport.max_ms}
                          </div>
                        </div>
                      </div>
                      <div className="max-h-24 overflow-y-auto font-mono text-[10.5px] text-slate-500 dark:text-slate-400 space-y-0.5">
                        {pingReport.samples.map((s, idx) => (
                          <div key={idx}>{s}</div>
                        ))}
                      </div>
                    </div>
                  )}
                </div>
              </div>

              {/* Fast LAN Subnet Scanner */}
              <div className="p-4 rounded-xl border border-slate-200 dark:border-slate-700 bg-slate-50/60 dark:bg-slate-800/50 space-y-3">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div>
                    <div className="font-bold text-slate-800 dark:text-slate-100">
                      Quét nhanh dải IP LAN (Tìm thiết bị kể cả khi tắt ONVIF Discovery)
                    </div>
                    <div className="text-[11px] text-slate-500">
                      Quét song song các cổng 80, 554, 8000, 37777, 34567, 8899 trên cả dải mạng nội bộ.
                    </div>
                  </div>
                  <div className="flex items-center gap-1.5 flex-wrap">
                    <input
                      value={subnetPrefix}
                      onChange={(e) => setSubnetPrefix(e.target.value)}
                      className="input-field font-mono w-28"
                      placeholder="192.168.1"
                    />
                    <span>.</span>
                    <input
                      type="number"
                      min={1}
                      max={254}
                      value={subnetStart}
                      onChange={(e) => setSubnetStart(Number(e.target.value) || 1)}
                      className="input-field w-16"
                    />
                    <span>→</span>
                    <input
                      type="number"
                      min={1}
                      max={254}
                      value={subnetEnd}
                      onChange={(e) => setSubnetEnd(Number(e.target.value) || 254)}
                      className="input-field w-16"
                    />
                    <button onClick={runSubnetScan} disabled={subnetBusy} className="btn-primary !py-1.5 text-xs">
                      <Search className={`w-3.5 h-3.5 ${subnetBusy ? "animate-spin" : ""}`} />
                      {subnetBusy ? "Đang quét dải IP..." : "Quét dải IP"}
                    </button>
                  </div>
                </div>

                {subnetHits.length > 0 && (
                  <div className="grid grid-cols-1 md:grid-cols-2 gap-2 max-h-52 overflow-y-auto">
                    {subnetHits.map((h) => (
                      <div
                        key={h.ip}
                        className="p-2.5 rounded-xl bg-white dark:bg-slate-900 border border-slate-200 dark:border-slate-700 flex items-center justify-between gap-2"
                      >
                        <div className="min-w-0">
                          <div className="font-mono font-bold text-slate-800 dark:text-slate-100">
                            {h.ip}{" "}
                            <span className="text-[10.5px] font-normal text-emerald-600">
                              ({h.latency_ms}ms)
                            </span>
                          </div>
                          <div className="text-[10.5px] text-slate-500 truncate">{h.guessed_type}</div>
                          <div className="text-[10px] font-mono text-blue-600 dark:text-blue-400">
                            Cổng mở: {h.open_ports.join(", ")}
                          </div>
                        </div>
                        <button
                          onClick={() => {
                            setTargetIp(h.ip);
                            onNotify(`Đã chọn IP ${h.ip} để kiểm tra chi tiết.`);
                          }}
                          className="btn-secondary !py-1 !px-2 text-[11px] shrink-0"
                        >
                          Kiểm tra
                        </button>
                      </div>
                    ))}
                  </div>
                )}
              </div>
            </div>
          )}

          {/* TAB 4: LENS FOV & DORI */}
          {tab === "lens" && (
            <div className="grid grid-cols-1 lg:grid-cols-2 gap-5">
              <div className="p-4 rounded-xl border border-slate-200 dark:border-slate-700 bg-slate-50/60 dark:bg-slate-800/50 space-y-3">
                <div className="font-bold text-slate-800 dark:text-slate-100">
                  Thông số ống kính &amp; vị trí lắp đặt
                </div>
                <div className="grid grid-cols-2 gap-3">
                  <label className="space-y-1">
                    <span className="font-semibold text-slate-600 dark:text-slate-300">Tiêu cự ống kính</span>
                    <select
                      value={focalMm}
                      onChange={(e) => setFocalMm(Number(e.target.value))}
                      className="input-field w-full"
                    >
                      {[2.8, 3.6, 4.0, 6.0, 8.0, 12.0].map((mm) => (
                        <option key={mm} value={mm}>
                          {mm} mm {mm === 2.8 ? "(Góc siêu rộng)" : mm === 3.6 ? "(Phổ thông)" : mm >= 6 ? "(Soi xa / Biển số)" : ""}
                        </option>
                      ))}
                    </select>
                  </label>
                  <label className="space-y-1">
                    <span className="font-semibold text-slate-600 dark:text-slate-300">Cảm biến CMOS</span>
                    <select
                      value={sensorSize}
                      onChange={(e) => setSensorSize(e.target.value as "1/2.8" | "1/3" | "1/1.8")}
                      className="input-field w-full"
                    >
                      <option value="1/2.8">1/2.8&quot; (Phổ biến nhất)</option>
                      <option value="1/3">1/3&quot; (Phổ thông cũ)</option>
                      <option value="1/1.8">1/1.8&quot; (ColorVu / Full-Color cao cấp)</option>
                    </select>
                  </label>
                  <label className="space-y-1">
                    <span className="font-semibold text-slate-600 dark:text-slate-300">Độ phân giải ngang</span>
                    <select
                      value={lensResW}
                      onChange={(e) => setLensResW(Number(e.target.value))}
                      className="input-field w-full"
                    >
                      <option value={1920}>2MP (1920 px)</option>
                      <option value={2560}>4MP (2560 px)</option>
                      <option value={2880}>5MP (2880 px)</option>
                      <option value={3840}>8MP 4K (3840 px)</option>
                    </select>
                  </label>
                  <label className="space-y-1">
                    <span className="font-semibold text-slate-600 dark:text-slate-300">Khoảng cách tới mục tiêu (m)</span>
                    <input
                      type="number"
                      min={1}
                      max={100}
                      value={targetDistM}
                      onChange={(e) => setTargetDistM(Math.max(1, Number(e.target.value) || 5))}
                      className="input-field w-full"
                    />
                  </label>
                </div>
                <div className="p-3 rounded-xl bg-white dark:bg-slate-900 border border-slate-200 dark:border-slate-700 flex justify-between">
                  <div>
                    <div className="text-[10.5px] text-slate-500">Góc mở Ngang × Dọc</div>
                    <div className="font-bold text-sm text-blue-600 dark:text-blue-400">
                      {lensCalc.hFovDeg}° × {lensCalc.vFovDeg}°
                    </div>
                  </div>
                  <div className="text-right">
                    <div className="text-[10.5px] text-slate-500">Ở khoảng cách {targetDistM}m</div>
                    <div className="font-bold text-sm text-emerald-600 dark:text-emerald-400">
                      Rộng {lensCalc.sceneWidthM}m ({lensCalc.ppmAtDist} px/m)
                    </div>
                  </div>
                </div>
              </div>

              <div className="p-4 rounded-xl border border-indigo-200/80 dark:border-indigo-800/60 bg-indigo-50/40 dark:bg-indigo-950/25 space-y-2.5">
                <div className="font-bold text-indigo-900 dark:text-indigo-200">
                  Khoảng cách chuẩn DORI (IEC 62676-4)
                </div>
                {[
                  { name: "D · Phát hiện có người (Detect — 25 px/m)", val: `${lensCalc.detectM} m`, bar: 100, color: "bg-slate-400" },
                  { name: "O · Quan sát đặc điểm quần áo (Observe — 62 px/m)", val: `${lensCalc.observeM} m`, bar: 65, color: "bg-sky-500" },
                  { name: "R · Nhận dạng người quen (Recognize — 125 px/m)", val: `${lensCalc.recognizeM} m`, bar: 40, color: "bg-blue-600" },
                  { name: "I · Nhận diện rõ mặt / Đọc biển số (Identify — 250 px/m)", val: `${lensCalc.identifyM} m`, bar: 22, color: "bg-emerald-600" },
                ].map((r) => (
                  <div key={r.name} className="p-2.5 rounded-xl bg-white dark:bg-slate-900 border border-slate-200/80 dark:border-slate-700">
                    <div className="flex justify-between font-semibold mb-1">
                      <span>{r.name}</span>
                      <span className="text-blue-600 dark:text-blue-400 font-bold">{r.val}</span>
                    </div>
                    <div className="h-1.5 w-full rounded-full bg-slate-200 dark:bg-slate-800 overflow-hidden">
                      <div className={`h-full rounded-full ${r.color}`} style={{ width: `${r.bar}%` }} />
                    </div>
                  </div>
                ))}
              </div>
            </div>
          )}

          {/* TAB 5: SITE HANDOVER & ACCEPTANCE REPORT */}
          {tab === "handover" && (
            <div className="space-y-4">
              <div className="grid grid-cols-1 md:grid-cols-3 gap-3 p-4 rounded-xl border border-slate-200 dark:border-slate-700 bg-slate-50/60 dark:bg-slate-800/50">
                <label className="space-y-1">
                  <span className="font-semibold text-slate-600 dark:text-slate-300">Tên công trình / Dự án</span>
                  <input
                    value={siteName}
                    onChange={(e) => setSiteName(e.target.value)}
                    className="input-field w-full"
                    placeholder="VD: Hệ thống Camera Nhà xưởng A"
                  />
                </label>
                <label className="space-y-1">
                  <span className="font-semibold text-slate-600 dark:text-slate-300">Khách hàng / Đại diện</span>
                  <input
                    value={customerName}
                    onChange={(e) => setCustomerName(e.target.value)}
                    className="input-field w-full"
                    placeholder="Anh/Chị..."
                  />
                </label>
                <label className="space-y-1">
                  <span className="font-semibold text-slate-600 dark:text-slate-300">SĐT Khách hàng</span>
                  <input
                    value={customerPhone}
                    onChange={(e) => setCustomerPhone(e.target.value)}
                    className="input-field w-full"
                    placeholder="09xx..."
                  />
                </label>
                <label className="md:col-span-2 space-y-1">
                  <span className="font-semibold text-slate-600 dark:text-slate-300">Địa chỉ lắp đặt</span>
                  <input
                    value={address}
                    onChange={(e) => setAddress(e.target.value)}
                    className="input-field w-full"
                    placeholder="Số nhà, đường, quận/huyện..."
                  />
                </label>
                <label className="space-y-1">
                  <span className="font-semibold text-slate-600 dark:text-slate-300">Thời hạn bảo hành (tháng)</span>
                  <input
                    type="number"
                    min={0}
                    max={60}
                    value={warrantyMonths}
                    onChange={(e) => setWarrantyMonths(Number(e.target.value) || 24)}
                    className="input-field w-full"
                  />
                </label>
                <label className="space-y-1">
                  <span className="font-semibold text-slate-600 dark:text-slate-300">Kỹ thuật viên thi công</span>
                  <input
                    value={techName}
                    onChange={(e) => setTechName(e.target.value)}
                    className="input-field w-full"
                    placeholder="Họ tên KTV..."
                  />
                </label>
                <label className="space-y-1">
                  <span className="font-semibold text-slate-600 dark:text-slate-300">SĐT Bảo hành / KTV</span>
                  <input
                    value={techPhone}
                    onChange={(e) => setTechPhone(e.target.value)}
                    className="input-field w-full"
                    placeholder="09xx..."
                  />
                </label>
                <div className="flex items-end">
                  <div className="text-[11px] text-slate-500">
                    Tự động đính kèm: <b>{cameras.length} Camera</b> · <b>{nvrs.length} Đầu thu</b> ·{" "}
                    <b>{switches.length} Switch PoE</b> (kèm sơ đồ cổng).
                  </div>
                </div>
              </div>

              <div className="p-4 rounded-xl border border-slate-200 dark:border-slate-700 bg-white dark:bg-slate-900 space-y-2">
                <div className="font-bold text-slate-800 dark:text-slate-100 flex items-center gap-1.5">
                  <CheckSquare className="w-4 h-4 text-emerald-500" />
                  Checklist Nghiệm thu 10 hạng mục chuẩn thi công
                </div>
                <div className="grid grid-cols-1 md:grid-cols-2 gap-2">
                  {checklist.map((item, idx) => (
                    <label
                      key={idx}
                      className="flex items-start gap-2 p-2 rounded-lg bg-slate-50 dark:bg-slate-800/60 cursor-pointer"
                    >
                      <input
                        type="checkbox"
                        checked={item.checked}
                        onChange={(e) => {
                          const next = [...checklist];
                          next[idx] = { ...next[idx], checked: e.target.checked };
                          setChecklist(next);
                        }}
                        className="mt-0.5"
                      />
                      <span className="text-[11.5px] leading-snug">{item.label}</span>
                    </label>
                  ))}
                </div>
                <textarea
                  rows={2}
                  value={handoverNotes}
                  onChange={(e) => setHandoverNotes(e.target.value)}
                  className="input-field w-full mt-2"
                  placeholder="Ghi chú bàn giao thêm (vị trí hộp nguồn tổng, lịch bảo trì định kỳ...)"
                />
                <div className="flex justify-end pt-2">
                  <button
                    onClick={handleExportHandover}
                    disabled={exporting}
                    className="btn-primary text-xs px-4 py-2 rounded-xl"
                  >
                    <FileText className="w-3.5 h-3.5" />
                    {exporting ? "Đang tạo biên bản..." : "Xuất & Mở Biên bản Bàn giao (In / PDF)"}
                  </button>
                </div>
              </div>
            </div>
          )}

          {/* TAB 6: VENDOR CHEAT SHEET */}
          {tab === "cheatsheet" && (
            <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
              {VENDOR_CHEATSHEET.map((v) => (
                <div
                  key={v.brand}
                  className="p-3.5 rounded-xl border border-slate-200 dark:border-slate-700 bg-slate-50/70 dark:bg-slate-800/60 space-y-1.5"
                >
                  <div className="flex items-center justify-between">
                    <span className="font-bold text-slate-800 dark:text-slate-100">{v.brand}</span>
                    <span className="text-[10.5px] font-mono text-blue-600 dark:text-blue-400">
                      {v.ports}
                    </span>
                  </div>
                  <div className="flex items-center justify-between gap-2 bg-white dark:bg-slate-900 px-2.5 py-1.5 rounded-lg border border-slate-200/80 dark:border-slate-700 font-mono text-[10.5px]">
                    <span className="truncate">{v.mainRtsp}</span>
                    <button
                      onClick={() => copyText(v.mainRtsp)}
                      className="p-1 hover:text-blue-600 shrink-0"
                      title="Sao chép Main RTSP"
                    >
                      <Copy className="w-3 h-3" />
                    </button>
                  </div>
                  <div className="flex items-center justify-between gap-2 bg-white dark:bg-slate-900 px-2.5 py-1.5 rounded-lg border border-slate-200/80 dark:border-slate-700 font-mono text-[10.5px] text-slate-500">
                    <span className="truncate">{v.subRtsp}</span>
                    <button
                      onClick={() => copyText(v.subRtsp)}
                      className="p-1 hover:text-blue-600 shrink-0"
                      title="Sao chép Sub RTSP"
                    >
                      <Copy className="w-3 h-3" />
                    </button>
                  </div>
                  <div className="text-[11px] text-slate-600 dark:text-slate-300 leading-snug">
                    {v.note}
                  </div>
                </div>
              ))}
            </div>
          )}
        </div>
      </div>
    </div>
  );
};
