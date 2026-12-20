import React, { useEffect, useMemo, useState } from "react";
import {
  AlertTriangle,
  CheckCircle2,
  Download,
  ExternalLink,
  Globe,
  KeyRound,
  Layers,
  Network,
  Plus,
  Radar,
  RefreshCw,
  Search,
  ShieldCheck,
  X,
} from "lucide-react";
import { api } from "../api";
import type {
  Camera,
  NetworkInterfaceInfo,
  SadpActionOutcome,
  SadpDevice,
} from "../types";

interface SadpToolsModalProps {
  onClose: () => void;
  onRefreshApp: () => void;
  onNotify: (msg: string) => void;
}

export const SadpToolsModal: React.FC<SadpToolsModalProps> = ({
  onClose,
  onRefreshApp,
  onNotify,
}) => {
  const [nics, setNics] = useState<NetworkInterfaceInfo[]>([]);
  const [bindIp, setBindIp] = useState<string>("all");
  const [devices, setDevices] = useState<SadpDevice[]>([]);
  const [scanning, setScanning] = useState(false);
  const [filterText, setFilterText] = useState("");
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [checkedIds, setCheckedIds] = useState<string[]>([]);

  // Single-device network modify form
  const [newIp, setNewIp] = useState("");
  const [subnetMask, setSubnetMask] = useState("255.255.255.0");
  const [gateway, setGateway] = useState("");
  const [httpPort, setHttpPort] = useState(80);
  const [dhcp, setDhcp] = useState(false);
  const [username, setUsername] = useState("admin");
  const [password, setPassword] = useState("");
  const [busyAction, setBusyAction] = useState(false);

  // Activate new device form
  const [actPassword, setActPassword] = useState("");
  const [actConfirm, setActConfirm] = useState("");

  // Batch sequential IP dialog
  const [showBatchModal, setShowBatchModal] = useState(false);
  const [batchStartIp, setBatchStartIp] = useState("192.168.1.101");
  const [batchMask, setBatchMask] = useState("255.255.255.0");
  const [batchGw, setBatchGw] = useState("192.168.1.1");
  const [batchDhcp, setBatchDhcp] = useState(false);
  const [batchUser, setBatchUser] = useState("admin");
  const [batchPass, setBatchPass] = useState("");
  const [batchOutcomes, setBatchOutcomes] = useState<SadpActionOutcome[] | null>(null);

  const runScan = async (nicIp?: string) => {
    setScanning(true);
    try {
      const targetBind = nicIp ?? bindIp;
      const list = await api.sadpDiscoverDevices(targetBind === "all" ? null : targetBind);
      setDevices(list);
      if (list.length > 0 && !list.some((d) => d.id === selectedId)) {
        selectDevice(list[0]);
      }
      onNotify(`SADP / ConfigTool tìm thấy ${list.length} thiết bị trên mạng LAN.`);
    } catch (e) {
      onNotify(`Lỗi quét SADP: ${e}`);
    } finally {
      setScanning(false);
    }
  };

  useEffect(() => {
    api
      .listNetworkInterfaces()
      .then((list) => setNics(list))
      .catch(() => {});
    runScan("all");
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const selectDevice = (dev: SadpDevice) => {
    setSelectedId(dev.id);
    setNewIp(dev.ip);
    setSubnetMask(dev.subnet_mask || "255.255.255.0");
    setGateway(
      dev.gateway ||
        (dev.ip.includes(".") ? `${dev.ip.split(".").slice(0, 3).join(".")}.1` : "")
    );
    setHttpPort(dev.http_port || 80);
    setDhcp(dev.dhcp);
  };

  const selectedDev = useMemo(
    () => devices.find((d) => d.id === selectedId) || null,
    [devices, selectedId]
  );

  const filteredDevices = useMemo(() => {
    const q = filterText.trim().toLowerCase();
    if (!q) return devices;
    return devices.filter(
      (d) =>
        d.ip.toLowerCase().includes(q) ||
        d.mac.toLowerCase().includes(q) ||
        d.serial.toLowerCase().includes(q) ||
        d.model.toLowerCase().includes(q) ||
        d.brand.toLowerCase().includes(q) ||
        d.protocol.toLowerCase().includes(q)
    );
  }, [devices, filterText]);

  const toggleCheck = (id: string) => {
    setCheckedIds((prev) =>
      prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id]
    );
  };

  const toggleCheckAll = () => {
    if (checkedIds.length === filteredDevices.length && filteredDevices.length > 0) {
      setCheckedIds([]);
    } else {
      setCheckedIds(filteredDevices.map((d) => d.id));
    }
  };

  const handleModifyNetwork = async () => {
    if (!selectedDev) return;
    if (!password.trim()) {
      onNotify("Vui lòng nhập mật khẩu quản trị của thiết bị để áp dụng đổi IP.");
      return;
    }
    setBusyAction(true);
    try {
      const msg = await api.sadpModifyNetwork({
        protocol: selectedDev.protocol,
        brand: selectedDev.brand,
        current_ip: selectedDev.ip,
        mac: selectedDev.mac,
        new_ip: newIp.trim(),
        subnet_mask: subnetMask.trim(),
        gateway: gateway.trim(),
        http_port: httpPort || 80,
        dhcp,
        username: username.trim() || "admin",
        password,
        bind_ip: bindIp === "all" ? null : bindIp,
      });
      onNotify(msg);
      setTimeout(() => runScan(), 1800);
    } catch (e) {
      onNotify(`${e}`);
    } finally {
      setBusyAction(false);
    }
  };

  const handleActivate = async () => {
    if (!selectedDev) return;
    if (actPassword.length < 8 || actPassword.length > 16) {
      onNotify("Mật khẩu kích hoạt phải từ 8 đến 16 ký tự (gồm chữ + số).");
      return;
    }
    if (actPassword !== actConfirm) {
      onNotify("Mật khẩu xác nhận không khớp.");
      return;
    }
    setBusyAction(true);
    try {
      const msg = await api.sadpActivateDevice({
        protocol: selectedDev.protocol,
        ip: selectedDev.ip,
        mac: selectedDev.mac,
        http_port: selectedDev.http_port || 80,
        new_password: actPassword,
        bind_ip: bindIp === "all" ? null : bindIp,
      });
      onNotify(msg);
      setPassword(actPassword);
      setActPassword("");
      setActConfirm("");
      setTimeout(() => runScan(), 1500);
    } catch (e) {
      onNotify(`${e}`);
    } finally {
      setBusyAction(false);
    }
  };

  const handleExportResetXml = async () => {
    if (!selectedDev) return;
    setBusyAction(true);
    try {
      const path = await api.sadpExportResetXml(
        selectedDev.mac,
        selectedDev.ip,
        selectedDev.serial,
        bindIp === "all" ? null : bindIp
      );
      onNotify(`Đã xuất file XML Reset mật khẩu: ${path}`);
    } catch (e) {
      onNotify(`${e}`);
    } finally {
      setBusyAction(false);
    }
  };

  const handleExportCsv = async () => {
    if (devices.length === 0) {
      onNotify("Chưa có thiết bị nào để xuất CSV.");
      return;
    }
    try {
      const path = await api.sadpExportCsv(devices);
      onNotify(`Đã xuất danh sách ${devices.length} thiết bị ra CSV: ${path}`);
    } catch (e) {
      onNotify(`Lỗi xuất CSV: ${e}`);
    }
  };

  const handleAddDevicesToApp = async (targets: SadpDevice[]) => {
    if (targets.length === 0) return;
    setBusyAction(true);
    let okCount = 0;
    for (const d of targets) {
      const bLow = d.brand.toLowerCase();
      const user = username.trim() || "admin";
      const pass = password;
      const auth = pass ? `${encodeURIComponent(user)}:${encodeURIComponent(pass)}@` : "";
      const rtspPort = d.rtsp_port || 554;
      let mainRtsp = `rtsp://${auth}${d.ip}:${rtspPort}/cam/realmonitor?channel=1&subtype=0`;
      let subRtsp = `rtsp://${auth}${d.ip}:${rtspPort}/cam/realmonitor?channel=1&subtype=1`;
      let proto = "dhip";
      if (bLow.includes("hik") || bLow.includes("hilook") || bLow.includes("ezviz")) {
        mainRtsp = `rtsp://${auth}${d.ip}:${rtspPort}/Streaming/Channels/101`;
        subRtsp = `rtsp://${auth}${d.ip}:${rtspPort}/Streaming/Channels/102`;
        proto = "isapi";
      } else if (d.protocol === "ONVIF") {
        mainRtsp = `rtsp://${auth}${d.ip}:${rtspPort}/stream1`;
        subRtsp = `rtsp://${auth}${d.ip}:${rtspPort}/stream2`;
        proto = "onvif";
      }
      const cam: Camera = {
        id: "",
        name: `${d.brand} ${d.ip}`,
        brand: d.brand,
        model: d.model,
        ip: d.ip,
        port: rtspPort,
        onvif_port: d.http_port || 80,
        username: user,
        password: pass,
        main_rtsp: mainRtsp,
        sub_rtsp: subRtsp,
        use_tcp: true,
        stream_profile: "sub",
        group_name: "SADP Import",
        nvr_id: null,
        channel: 1,
        recording_mode: "off",
        ai_enabled: false,
        status: "online",
        serial: d.serial,
        mac: d.mac,
        role: "normal",
        ptz_supported: true,
        control_protocol: proto,
        created_at: "",
      };
      try {
        await api.saveCamera(cam);
        okCount += 1;
      } catch {
        // continue
      }
    }
    setBusyAction(false);
    onRefreshApp();
    onNotify(`Đã thêm ${okCount}/${targets.length} thiết bị vào CCTV Manager!`);
    runScan();
  };

  const handleRunBatchIp = async () => {
    const selected = devices.filter((d) => checkedIds.includes(d.id));
    if (selected.length === 0) return;
    if (!batchPass.trim()) {
      onNotify("Vui lòng nhập mật khẩu quản trị chung cho các thiết bị cần đổi IP.");
      return;
    }
    setBusyAction(true);
    try {
      const outcomes = await api.sadpBatchModifyIp({
        devices: selected.map((d) => ({
          protocol: d.protocol,
          brand: d.brand,
          current_ip: d.ip,
          mac: d.mac,
          http_port: d.http_port || 80,
          model: d.model,
        })),
        start_ip: batchStartIp.trim(),
        subnet_mask: batchMask.trim(),
        gateway: batchGw.trim(),
        dhcp: batchDhcp,
        username: batchUser.trim() || "admin",
        password: batchPass,
        bind_ip: bindIp === "all" ? null : bindIp,
      });
      setBatchOutcomes(outcomes);
      const ok = outcomes.filter((o) => o.ok).length;
      onNotify(`Đổi IP hàng loạt hoàn tất: ${ok}/${outcomes.length} thiết bị thành công!`);
      setTimeout(() => runScan(), 2000);
    } catch (e) {
      onNotify(`Lỗi đổi IP hàng loạt: ${e}`);
    } finally {
      setBusyAction(false);
    }
  };

  const openWeb = async (dev: SadpDevice, useIe: boolean) => {
    const p = dev.http_port && dev.http_port !== 80 ? `:${dev.http_port}` : "";
    const url = `http://${dev.ip}${p}`;
    try {
      if (useIe) {
        const msg = await api.openUrlInIeMode(url, "ie_com");
        onNotify(msg);
      } else {
        await api.openUrlInBrowser(url);
        onNotify(`Đang mở Web cấu hình: ${url}`);
      }
    } catch (e) {
      onNotify(`Không mở được ${url}: ${e}`);
    }
  };

  const openBatchModalWithDefaults = () => {
    const first = devices.find((d) => checkedIds.includes(d.id));
    if (first && first.ip.includes(".")) {
      const prefix = first.ip.split(".").slice(0, 3).join(".");
      setBatchStartIp(`${prefix}.101`);
      setBatchGw(`${prefix}.1`);
      setBatchMask(first.subnet_mask || "255.255.255.0");
    }
    setBatchPass(password);
    setBatchOutcomes(null);
    setShowBatchModal(true);
  };

  return (
    <div className="fixed inset-0 z-40 bg-slate-950/55 backdrop-blur-sm flex items-center justify-center p-3">
      <div className="w-full max-w-[1260px] h-[90vh] rounded-2xl bg-white dark:bg-slate-900 border border-slate-200 dark:border-slate-700 shadow-2xl flex flex-col overflow-hidden">
        {/* Top Header */}
        <div className="px-5 py-3 border-b border-slate-200 dark:border-slate-800 flex flex-wrap items-center justify-between gap-2 bg-slate-50/85 dark:bg-slate-900">
          <div className="flex items-center gap-2.5">
            <div className="w-8 h-8 rounded-xl bg-blue-600 text-white flex items-center justify-center shadow-sm">
              <Radar className="w-4 h-4" />
            </div>
            <div>
              <div className="font-bold text-sm text-slate-800 dark:text-slate-100">
                SADP Tools · ConfigTool Đa Hãng (Hikvision · Dahua · KBVision · IMOU · ONVIF)
              </div>
              <div className="text-[11px] text-slate-500 dark:text-slate-400">
                Dò thiết bị xuyên lớp mạng (UDP Multicast 37020 / 37810 / 3702), kích hoạt camera mới, đổi IP hàng loạt &amp; xuất XML Reset mật khẩu.
              </div>
            </div>
          </div>
          <button
            onClick={onClose}
            className="p-1.5 rounded-xl hover:bg-slate-200/70 dark:hover:bg-slate-800 text-slate-500"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        {/* Toolbar */}
        <div className="px-5 py-2.5 border-b border-slate-200/80 dark:border-slate-800 flex flex-wrap items-center justify-between gap-2 text-xs">
          <div className="flex items-center gap-2 flex-wrap">
            <select
              value={bindIp}
              onChange={(e) => setBindIp(e.target.value)}
              className="input-field !py-1.5 !text-xs w-52"
              title="Chọn card mạng để phát gói SADP/DHIP Multicast"
            >
              <option value="all">Tất cả card mạng (Khuyên dùng)</option>
              {nics.map((n) => (
                <option key={n.ip} value={n.ip}>
                  {n.name} ({n.ip})
                </option>
              ))}
            </select>

            <button
              onClick={() => runScan()}
              disabled={scanning}
              className="btn-primary !py-1.5 !px-3.5 text-xs rounded-xl"
            >
              <RefreshCw className={`w-3.5 h-3.5 ${scanning ? "animate-spin" : ""}`} />
              {scanning ? "Đang dò SADP / DHIP..." : "Quét thiết bị"}
            </button>

            <div className="relative">
              <Search className="w-3.5 h-3.5 text-slate-400 absolute left-2.5 top-1/2 -translate-y-1/2 pointer-events-none" />
              <input
                value={filterText}
                onChange={(e) => setFilterText(e.target.value)}
                placeholder="Lọc IP, MAC, Serial, Model..."
                className="input-field !pl-8 !py-1.5 !text-xs w-52"
              />
            </div>
          </div>

          <div className="flex items-center gap-2 flex-wrap">
            {checkedIds.length > 0 && (
              <>
                <button
                  onClick={openBatchModalWithDefaults}
                  className="px-3 py-1.5 rounded-xl bg-amber-500 hover:bg-amber-600 text-white font-semibold flex items-center gap-1.5 shadow-sm transition"
                >
                  <Layers className="w-3.5 h-3.5" />
                  Đổi IP hàng loạt ({checkedIds.length})
                </button>
                <button
                  onClick={() =>
                    handleAddDevicesToApp(devices.filter((d) => checkedIds.includes(d.id)))
                  }
                  disabled={busyAction}
                  className="px-3 py-1.5 rounded-xl bg-emerald-600 hover:bg-emerald-700 text-white font-semibold flex items-center gap-1.5 shadow-sm transition"
                >
                  <Plus className="w-3.5 h-3.5" />
                  Thêm vào App ({checkedIds.length})
                </button>
              </>
            )}
            <button
              onClick={handleExportCsv}
              className="btn-secondary !py-1.5 !px-3 text-xs rounded-xl"
            >
              <Download className="w-3.5 h-3.5" />
              Xuất Excel (CSV)
            </button>
          </div>
        </div>

        {/* Main Split: Left Device Table + Right SADP Config Panel */}
        <div className="flex-1 flex min-h-0 overflow-hidden">
          {/* Left Table */}
          <div className="flex-1 overflow-auto border-r border-slate-200 dark:border-slate-800">
            <table className="w-full text-left border-collapse text-xs">
              <thead className="sticky top-0 z-10 bg-slate-100 dark:bg-slate-800/95 text-slate-600 dark:text-slate-300 font-bold border-b border-slate-200 dark:border-slate-700">
                <tr>
                  <th className="py-2.5 px-3 w-8">
                    <input
                      type="checkbox"
                      checked={
                        filteredDevices.length > 0 &&
                        checkedIds.length === filteredDevices.length
                      }
                      onChange={toggleCheckAll}
                    />
                  </th>
                  <th className="py-2.5 px-2">Trạng thái</th>
                  <th className="py-2.5 px-2">Hãng / Model</th>
                  <th className="py-2.5 px-2">Địa chỉ IPv4</th>
                  <th className="py-2.5 px-2">Cổng</th>
                  <th className="py-2.5 px-2">MAC / Serial</th>
                  <th className="py-2.5 px-2">Firmware</th>
                  <th className="py-2.5 px-2 text-right">Mở Web</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-slate-200/70 dark:divide-slate-800">
                {filteredDevices.length === 0 ? (
                  <tr>
                    <td
                      colSpan={8}
                      className="py-16 text-center text-slate-500 dark:text-slate-400"
                    >
                      {scanning
                        ? "Đang phát gói Multicast SADP (37020) · DHIP (37810) · ONVIF (3702) trên các card mạng..."
                        : "Chưa phát hiện thiết bị nào. Đảm bảo máy tính cùng mạng Switch/Router với camera và bấm Quét thiết bị."}
                    </td>
                  </tr>
                ) : (
                  filteredDevices.map((d) => {
                    const isSel = d.id === selectedId;
                    return (
                      <tr
                        key={d.id}
                        onClick={() => selectDevice(d)}
                        className={`cursor-pointer transition ${
                          isSel
                            ? "bg-blue-50/90 dark:bg-blue-950/40"
                            : "hover:bg-slate-50 dark:hover:bg-slate-800/40"
                        }`}
                      >
                        <td
                          className="py-2.5 px-3"
                          onClick={(e) => {
                            e.stopPropagation();
                            toggleCheck(d.id);
                          }}
                        >
                          <input
                            type="checkbox"
                            checked={checkedIds.includes(d.id)}
                            onChange={() => {}}
                          />
                        </td>
                        <td className="py-2.5 px-2 whitespace-nowrap">
                          <div className="flex flex-col gap-1">
                            <span
                              className={`inline-flex items-center gap-1 px-2 py-0.5 rounded-full text-[10px] font-bold w-fit ${
                                d.activated
                                  ? "bg-emerald-100 dark:bg-emerald-950/60 text-emerald-700 dark:text-emerald-300"
                                  : "bg-amber-100 dark:bg-amber-950/70 text-amber-800 dark:text-amber-300"
                              }`}
                            >
                              {d.activated ? (
                                <CheckCircle2 className="w-3 h-3" />
                              ) : (
                                <AlertTriangle className="w-3 h-3" />
                              )}
                              {d.activated ? "Active" : "Inactive"}
                            </span>
                            {!d.same_subnet && (
                              <span className="text-[9.5px] px-1.5 py-0.5 rounded bg-rose-100 dark:bg-rose-950/70 text-rose-700 dark:text-rose-300 font-semibold w-fit">
                                Khác lớp mạng
                              </span>
                            )}
                          </div>
                        </td>
                        <td className="py-2.5 px-2">
                          <div className="font-bold text-slate-800 dark:text-slate-100 flex items-center gap-1.5">
                            <span>{d.brand}</span>
                            <span className="text-[9.5px] px-1.5 py-0.5 rounded bg-slate-200/80 dark:bg-slate-700 text-slate-600 dark:text-slate-300 font-semibold">
                              {d.protocol}
                            </span>
                            {d.already_saved && (
                              <span className="text-[9.5px] px-1.5 py-0.5 rounded bg-blue-100 dark:bg-blue-900/60 text-blue-700 dark:text-blue-300">
                                Đã lưu
                              </span>
                            )}
                          </div>
                          <div className="text-[11px] text-slate-500 dark:text-slate-400 truncate max-w-[180px]">
                            {d.model}
                          </div>
                        </td>
                        <td className="py-2.5 px-2 font-mono">
                          <div className="font-bold text-slate-800 dark:text-slate-100">
                            {d.ip}
                          </div>
                          <div className="text-[10px] text-slate-500">
                            {d.dhcp ? "DHCP" : "Tĩnh"} · GW {d.gateway || "-"}
                          </div>
                        </td>
                        <td className="py-2.5 px-2 font-mono text-[11px] text-slate-600 dark:text-slate-300">
                          <div>HTTP: {d.http_port}</div>
                          <div className="text-slate-400">Cmd: {d.command_port}</div>
                        </td>
                        <td className="py-2.5 px-2 font-mono text-[10.5px]">
                          <div className="text-slate-700 dark:text-slate-200">{d.mac || "-"}</div>
                          <div className="text-slate-400 truncate max-w-[160px]" title={d.serial}>
                            {d.serial || "-"}
                          </div>
                        </td>
                        <td className="py-2.5 px-2 text-[10.5px] text-slate-500 max-w-[130px] truncate" title={d.firmware}>
                          {d.firmware || "-"}
                        </td>
                        <td
                          className="py-2.5 px-2 text-right whitespace-nowrap"
                          onClick={(e) => e.stopPropagation()}
                        >
                          <div className="inline-flex items-center gap-1">
                            <button
                              onClick={() => openWeb(d, false)}
                              className="p-1.5 rounded-lg bg-slate-100 dark:bg-slate-800 hover:bg-blue-100 dark:hover:bg-blue-900/50 text-slate-700 dark:text-slate-200"
                              title="Mở Web trình duyệt mặc định"
                            >
                              <ExternalLink className="w-3.5 h-3.5" />
                            </button>
                            <button
                              onClick={() => openWeb(d, true)}
                              className="p-1.5 rounded-lg bg-amber-100 dark:bg-amber-950/70 hover:bg-amber-200 text-amber-800 dark:text-amber-300"
                              title="Mở bằng IE 32-bit (ActiveX) cho thiết bị đời cũ"
                            >
                              <Globe className="w-3.5 h-3.5" />
                            </button>
                          </div>
                        </td>
                      </tr>
                    );
                  })
                )}
              </tbody>
            </table>
          </div>

          {/* Right SADP Inspector & Network Config Panel */}
          <div className="w-[340px] shrink-0 overflow-y-auto p-4 bg-slate-50/70 dark:bg-slate-900/60 space-y-4 text-xs">
            {!selectedDev ? (
              <div className="py-16 text-center text-slate-500">
                Chọn một thiết bị ở bảng bên trái để xem thông số, đổi IP, kích hoạt hoặc xuất XML Reset mật khẩu.
              </div>
            ) : (
              <>
                <div className="p-3 rounded-xl bg-white dark:bg-slate-800/80 border border-slate-200 dark:border-slate-700 space-y-1">
                  <div className="flex items-center justify-between">
                    <span className="font-bold text-slate-800 dark:text-slate-100">
                      {selectedDev.brand} · {selectedDev.model}
                    </span>
                    <span className="text-[10px] px-1.5 py-0.5 rounded bg-blue-50 dark:bg-blue-950 text-blue-600 dark:text-blue-300 font-bold">
                      {selectedDev.protocol}
                    </span>
                  </div>
                  <div className="font-mono text-[10.5px] text-slate-500 dark:text-slate-400">
                    MAC: {selectedDev.mac || "N/A"}
                  </div>
                  <div className="font-mono text-[10.5px] text-slate-500 dark:text-slate-400 break-all">
                    SN: {selectedDev.serial || "N/A"}
                  </div>
                  <div className="flex gap-1.5 pt-2">
                    <button
                      onClick={() => handleAddDevicesToApp([selectedDev])}
                      disabled={busyAction}
                      className="flex-1 btn-primary !py-1.5 text-[11px] justify-center rounded-lg"
                    >
                      <Plus className="w-3.5 h-3.5" />
                      Thêm vào App
                    </button>
                    <button
                      onClick={() => openWeb(selectedDev, true)}
                      className="px-2.5 py-1.5 rounded-lg bg-amber-500 hover:bg-amber-600 text-white font-semibold text-[11px] flex items-center gap-1"
                    >
                      <Globe className="w-3.5 h-3.5" />
                      Mở IE
                    </button>
                  </div>
                </div>

                {/* Activate Panel if Inactive (or Hikvision SADP) */}
                {(!selectedDev.activated || selectedDev.protocol === "SADP") && (
                  <div className="p-3.5 rounded-xl bg-amber-50/80 dark:bg-amber-950/30 border border-amber-200 dark:border-amber-800/70 space-y-2.5">
                    <div className="font-bold text-amber-900 dark:text-amber-200 flex items-center gap-1.5">
                      <ShieldCheck className="w-4 h-4 text-amber-600" />
                      {selectedDev.activated
                        ? "Kích hoạt (Chỉ dùng cho máy mới Inactive)"
                        : "Thiết bị CHƯA KÍCH HOẠT (Inactive)"}
                    </div>
                    <input
                      type="password"
                      value={actPassword}
                      onChange={(e) => setActPassword(e.target.value)}
                      className="input-field w-full bg-white dark:bg-slate-900"
                      placeholder="Mật khẩu mới (8–16 ký tự, chữ + số)"
                    />
                    <input
                      type="password"
                      value={actConfirm}
                      onChange={(e) => setActConfirm(e.target.value)}
                      className="input-field w-full bg-white dark:bg-slate-900"
                      placeholder="Nhập lại mật khẩu kích hoạt"
                    />
                    <button
                      onClick={handleActivate}
                      disabled={busyAction}
                      className="w-full py-1.5 rounded-lg bg-amber-600 hover:bg-amber-700 text-white font-bold transition"
                    >
                      Kích hoạt thiết bị (Activate)
                    </button>
                  </div>
                )}

                {/* Modify Network Parameters */}
                <div className="p-3.5 rounded-xl bg-white dark:bg-slate-800/80 border border-slate-200 dark:border-slate-700 space-y-2.5">
                  <div className="font-bold text-slate-800 dark:text-slate-100 flex items-center justify-between">
                    <span className="flex items-center gap-1.5">
                      <Network className="w-4 h-4 text-blue-600" />
                      Đổi Thông số Mạng (IP / GW)
                    </span>
                    <label className="flex items-center gap-1.5 text-[11px] font-semibold cursor-pointer">
                      <input
                        type="checkbox"
                        checked={dhcp}
                        onChange={(e) => setDhcp(e.target.checked)}
                      />
                      Bật DHCP
                    </label>
                  </div>

                  <label className="block space-y-1">
                    <span className="text-[11px] text-slate-500">Địa chỉ IPv4 mới</span>
                    <input
                      value={newIp}
                      disabled={dhcp}
                      onChange={(e) => setNewIp(e.target.value)}
                      className="input-field w-full font-mono"
                    />
                  </label>
                  <div className="grid grid-cols-2 gap-2">
                    <label className="block space-y-1">
                      <span className="text-[11px] text-slate-500">Subnet Mask</span>
                      <input
                        value={subnetMask}
                        disabled={dhcp}
                        onChange={(e) => setSubnetMask(e.target.value)}
                        className="input-field w-full font-mono"
                      />
                    </label>
                    <label className="block space-y-1">
                      <span className="text-[11px] text-slate-500">Cổng HTTP</span>
                      <input
                        type="number"
                        value={httpPort}
                        onChange={(e) => setHttpPort(Number(e.target.value) || 80)}
                        className="input-field w-full font-mono"
                      />
                    </label>
                  </div>
                  <label className="block space-y-1">
                    <span className="text-[11px] text-slate-500">Gateway mặc định</span>
                    <input
                      value={gateway}
                      disabled={dhcp}
                      onChange={(e) => setGateway(e.target.value)}
                      className="input-field w-full font-mono"
                    />
                  </label>
                  <div className="grid grid-cols-2 gap-2 pt-1 border-t border-slate-200 dark:border-slate-700">
                    <label className="block space-y-1">
                      <span className="text-[11px] text-slate-500">Tài khoản</span>
                      <input
                        value={username}
                        onChange={(e) => setUsername(e.target.value)}
                        className="input-field w-full"
                      />
                    </label>
                    <label className="block space-y-1">
                      <span className="text-[11px] text-slate-500">Mật khẩu thiết bị *</span>
                      <input
                        type="password"
                        value={password}
                        onChange={(e) => setPassword(e.target.value)}
                        className="input-field w-full"
                        placeholder="Mật khẩu admin"
                      />
                    </label>
                  </div>
                  <button
                    onClick={handleModifyNetwork}
                    disabled={busyAction}
                    className="w-full btn-primary justify-center py-2 rounded-xl text-xs"
                  >
                    {busyAction ? "Đang áp dụng..." : "Áp dụng Đổi IP / Cấu hình mạng"}
                  </button>
                </div>

                {/* Forgot Password XML Export (Hikvision SADP) */}
                {selectedDev.protocol === "SADP" && (
                  <div className="p-3.5 rounded-xl bg-white dark:bg-slate-800/80 border border-slate-200 dark:border-slate-700 space-y-2">
                    <div className="font-bold text-slate-800 dark:text-slate-100 flex items-center gap-1.5">
                      <KeyRound className="w-4 h-4 text-rose-500" />
                      Quên mật khẩu (Hikvision Reset XML)
                    </div>
                    <div className="text-[11px] text-slate-500 dark:text-slate-400">
                      Trích xuất tệp <code>ResetPassword.xml</code> chứa mã <code>EncryptString</code> để gửi hãng/nhà phân phối lấy mã khôi phục.
                    </div>
                    <button
                      onClick={handleExportResetXml}
                      disabled={busyAction}
                      className="w-full btn-secondary justify-center py-1.5 text-xs rounded-lg"
                    >
                      <Download className="w-3.5 h-3.5" />
                      Xuất file XML Reset mật khẩu
                    </button>
                  </div>
                )}
              </>
            )}
          </div>
        </div>
      </div>

      {/* BATCH SEQUENTIAL IP MODAL */}
      {showBatchModal && (
        <div className="fixed inset-0 z-50 bg-slate-950/60 backdrop-blur-sm flex items-center justify-center p-4">
          <div className="w-full max-w-lg rounded-2xl bg-white dark:bg-slate-900 border border-slate-200 dark:border-slate-700 shadow-2xl overflow-hidden text-xs">
            <div className="px-5 py-3.5 border-b border-slate-200 dark:border-slate-800 flex items-center justify-between">
              <div className="font-bold text-sm flex items-center gap-2">
                <Layers className="w-4 h-4 text-amber-500" />
                Đổi IP hàng loạt tự tăng dần ({checkedIds.length} thiết bị)
              </div>
              <button
                onClick={() => setShowBatchModal(false)}
                className="p-1 rounded-lg hover:bg-slate-100 dark:hover:bg-slate-800"
              >
                <X className="w-4 h-4" />
              </button>
            </div>
            <div className="p-5 space-y-3">
              <div className="grid grid-cols-2 gap-3">
                <label className="space-y-1">
                  <span className="font-semibold text-slate-600 dark:text-slate-300">
                    IP bắt đầu (tự tăng +1)
                  </span>
                  <input
                    value={batchStartIp}
                    disabled={batchDhcp}
                    onChange={(e) => setBatchStartIp(e.target.value)}
                    className="input-field w-full font-mono"
                    placeholder="192.168.1.101"
                  />
                </label>
                <label className="space-y-1">
                  <span className="font-semibold text-slate-600 dark:text-slate-300">
                    Subnet Mask
                  </span>
                  <input
                    value={batchMask}
                    disabled={batchDhcp}
                    onChange={(e) => setBatchMask(e.target.value)}
                    className="input-field w-full font-mono"
                  />
                </label>
                <label className="space-y-1">
                  <span className="font-semibold text-slate-600 dark:text-slate-300">
                    Default Gateway
                  </span>
                  <input
                    value={batchGw}
                    disabled={batchDhcp}
                    onChange={(e) => setBatchGw(e.target.value)}
                    className="input-field w-full font-mono"
                  />
                </label>
                <label className="flex items-center gap-2 pt-5 cursor-pointer font-semibold">
                  <input
                    type="checkbox"
                    checked={batchDhcp}
                    onChange={(e) => setBatchDhcp(e.target.checked)}
                  />
                  Bật DHCP cho toàn bộ
                </label>
                <label className="space-y-1">
                  <span className="font-semibold text-slate-600 dark:text-slate-300">
                    Tài khoản chung
                  </span>
                  <input
                    value={batchUser}
                    onChange={(e) => setBatchUser(e.target.value)}
                    className="input-field w-full"
                  />
                </label>
                <label className="space-y-1">
                  <span className="font-semibold text-slate-600 dark:text-slate-300">
                    Mật khẩu chung *
                  </span>
                  <input
                    type="password"
                    value={batchPass}
                    onChange={(e) => setBatchPass(e.target.value)}
                    className="input-field w-full"
                  />
                </label>
              </div>

              {batchOutcomes && (
                <div className="max-h-40 overflow-y-auto rounded-xl border border-slate-200 dark:border-slate-700 p-2.5 space-y-1 bg-slate-50 dark:bg-slate-800/60">
                  {batchOutcomes.map((o, idx) => (
                    <div
                      key={idx}
                      className={`text-[11px] flex justify-between gap-2 ${
                        o.ok ? "text-emerald-700 dark:text-emerald-300" : "text-rose-600 dark:text-rose-400"
                      }`}
                    >
                      <span className="font-mono">
                        {o.old_ip} → {o.new_ip}
                      </span>
                      <span className="truncate">{o.message}</span>
                    </div>
                  ))}
                </div>
              )}
            </div>
            <div className="px-5 py-3.5 border-t border-slate-200 dark:border-slate-800 flex justify-end gap-2">
              <button onClick={() => setShowBatchModal(false)} className="btn-secondary text-xs">
                Đóng
              </button>
              <button
                onClick={handleRunBatchIp}
                disabled={busyAction}
                className="btn-primary text-xs"
              >
                {busyAction ? "Đang đổi IP..." : "Thực hiện Đổi IP hàng loạt"}
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
};
