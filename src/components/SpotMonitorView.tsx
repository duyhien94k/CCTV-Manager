import React, { useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { Maximize, Minimize, RefreshCw, Volume2, VolumeX } from "lucide-react";
import { api, isTauri } from "../api";
import type { Camera, SecurityEvent } from "../types";
import { setupH264WebRtcTransceivers, startGo2RtcWsMse } from "../utils/go2rtcPlayer";

export const SpotMonitorView: React.FC = () => {
  const params = new URLSearchParams(window.location.search);
  const initialCam = params.get("cam") || "";

  const [cameras, setCameras] = useState<Camera[]>([]);
  const [selectedId, setSelectedId] = useState<string>(initialCam);
  const [go2rtcPort, setGo2rtcPort] = useState<number>(19840);
  const [quality, setQuality] = useState<"main" | "sub">("main");
  const [muted, setMuted] = useState<boolean>(false);
  const [isFs, setIsFs] = useState<boolean>(false);
  const [alertBanner, setAlertBanner] = useState<string>("");
  const [retryTick, setRetryTick] = useState<number>(0);
  const videoRef = useRef<HTMLVideoElement | null>(null);

  useEffect(() => {
    const load = async () => {
      try {
        const [cams, st] = await Promise.all([api.listCameras(), api.getSystemStats()]);
        setCameras(cams);
        setGo2rtcPort(st.go2rtc_port || 19840);
        if (!selectedId && cams.length > 0) {
          setSelectedId(cams[0].id);
        }
      } catch {}
    };
    load();

    if (!isTauri()) return;
    let unlistenCam: (() => void) | null = null;
    let unlistenEv: (() => void) | null = null;

    listen<string>("spot-monitor-camera", (ev) => {
      if (ev.payload) setSelectedId(ev.payload);
    }).then((u) => {
      unlistenCam = u;
    });

    listen<SecurityEvent>("security-event-triggered", (ev) => {
      if (ev.payload?.camera_id) {
        setSelectedId(ev.payload.camera_id);
        setAlertBanner(`CẢNH BÁO: ${ev.payload.summary} (${ev.payload.camera_name})`);
        window.setTimeout(() => setAlertBanner(""), 12000);
      }
    }).then((u) => {
      unlistenEv = u;
    });

    const onFs = () => setIsFs(Boolean(document.fullscreenElement));
    document.addEventListener("fullscreenchange", onFs);

    return () => {
      if (unlistenCam) unlistenCam();
      if (unlistenEv) unlistenEv();
      document.removeEventListener("fullscreenchange", onFs);
    };
  }, []);

  const activeCam = cameras.find((c) => c.id === selectedId) || cameras[0] || null;
  const streamKey = activeCam ? `${activeCam.id}_${quality}` : "";

  useEffect(() => {
    if (!activeCam || !videoRef.current) return;
    let cancelled = false;
    let pc: RTCPeerConnection | null = null;
    let blackScreenTimer: number | null = null;
    let stopFallbackMse: (() => void) | null = null;
    let fellBackToMse = false;
    const abortCtrl = new AbortController();

    const switchToMse = () => {
      if (cancelled || fellBackToMse || !videoRef.current) return;
      fellBackToMse = true;
      if (blackScreenTimer) {
        clearTimeout(blackScreenTimer);
        blackScreenTimer = null;
      }
      if (pc) {
        try {
          pc.close();
        } catch {}
        pc = null;
      }
      stopFallbackMse = startGo2RtcWsMse(videoRef.current, go2rtcPort, streamKey);
    };

    const start = async () => {
      try {
        pc = new RTCPeerConnection({ iceServers: [] });
        setupH264WebRtcTransceivers(pc);
        pc.ontrack = (ev) => {
          if (!cancelled && !fellBackToMse && videoRef.current && ev.streams[0]) {
            videoRef.current.srcObject = ev.streams[0];
            videoRef.current.play().catch(() => {});
            if (blackScreenTimer) clearTimeout(blackScreenTimer);
            blackScreenTimer = window.setTimeout(() => {
              if (!cancelled && !fellBackToMse && videoRef.current && videoRef.current.videoWidth === 0) {
                switchToMse();
              }
            }, 5500);
          }
        };
        const offer = await pc.createOffer();
        await pc.setLocalDescription(offer);
        const timer = setTimeout(() => abortCtrl.abort(), 9000);
        const res = await fetch(
          `http://127.0.0.1:${go2rtcPort}/api/webrtc?src=${encodeURIComponent(streamKey)}`,
          {
            method: "POST",
            headers: { "Content-Type": "application/sdp" },
            body: offer.sdp,
            signal: abortCtrl.signal,
          }
        );
        clearTimeout(timer);
        if (!res.ok) throw new Error("WebRTC rejected");
        const answerSdp = await res.text();
        if (!cancelled && !fellBackToMse && pc) {
          await pc.setRemoteDescription({ type: "answer", sdp: answerSdp });
        }
      } catch {
        switchToMse();
      }
    };
    start();

    return () => {
      cancelled = true;
      abortCtrl.abort();
      if (blackScreenTimer) clearTimeout(blackScreenTimer);
      if (stopFallbackMse) stopFallbackMse();
      if (pc) pc.close();
      if (videoRef.current) {
        videoRef.current.pause();
        videoRef.current.srcObject = null;
        videoRef.current.removeAttribute("src");
        videoRef.current.load();
      }
    };
  }, [activeCam?.id, streamKey, go2rtcPort, retryTick]);

  return (
    <div className="h-screen w-screen bg-slate-950 text-white flex flex-col overflow-hidden select-none">
      {/* Compact Top Control Bar */}
      <div className="h-10 px-3 bg-slate-900/90 border-b border-slate-800 flex items-center justify-between gap-2 text-xs shrink-0">
        <div className="flex items-center gap-2">
          <span className="w-2 h-2 rounded-full bg-emerald-400 animate-pulse" />
          <span className="font-bold">Spot Monitor · Màn hình phụ</span>
          {activeCam && (
            <span className="px-2 py-0.5 rounded-full bg-blue-600/30 border border-blue-500/40 text-blue-300 text-[11px] font-semibold">
              {activeCam.name} ({activeCam.ip})
            </span>
          )}
        </div>

        <div className="flex items-center gap-1.5">
          <select
            value={selectedId}
            onChange={(e) => setSelectedId(e.target.value)}
            className="bg-slate-800 border border-slate-700 rounded-lg px-2 py-1 text-xs text-slate-100"
          >
            {cameras.map((c) => (
              <option key={c.id} value={c.id}>
                {c.name}
              </option>
            ))}
          </select>
          <button
            onClick={() => setQuality((q) => (q === "main" ? "sub" : "main"))}
            className="px-2.5 py-1 rounded-lg bg-slate-800 hover:bg-slate-700 font-bold text-[11px]"
          >
            {quality === "main" ? "HD" : "SD"}
          </button>
          <button
            onClick={() => setMuted((m) => !m)}
            className="p-1.5 rounded-lg bg-slate-800 hover:bg-slate-700"
            title={muted ? "Bật âm thanh" : "Tắt âm thanh"}
          >
            {muted ? <VolumeX className="w-3.5 h-3.5" /> : <Volume2 className="w-3.5 h-3.5 text-emerald-400" />}
          </button>
          <button
            onClick={() => setRetryTick((t) => t + 1)}
            className="p-1.5 rounded-lg bg-slate-800 hover:bg-slate-700"
            title="Kết nối lại"
          >
            <RefreshCw className="w-3.5 h-3.5" />
          </button>
          <button
            onClick={() => {
              if (!document.fullscreenElement) {
                document.documentElement.requestFullscreen().catch(() => {});
              } else {
                document.exitFullscreen().catch(() => {});
              }
            }}
            className="p-1.5 rounded-lg bg-slate-800 hover:bg-slate-700"
            title="Toàn màn hình"
          >
            {isFs ? <Minimize className="w-3.5 h-3.5" /> : <Maximize className="w-3.5 h-3.5" />}
          </button>
        </div>
      </div>

      {/* Live Video Area */}
      <div className="relative flex-1 bg-black flex items-center justify-center overflow-hidden">
        {alertBanner && (
          <div className="absolute top-3 left-1/2 -translate-x-1/2 z-20 px-4 py-2 rounded-xl bg-rose-600/95 text-white text-xs font-bold shadow-2xl animate-pulse">
            {alertBanner}
          </div>
        )}
        {activeCam ? (
          <video
            ref={videoRef}
            autoPlay
            muted={muted}
            playsInline
            className="w-full h-full object-contain bg-black"
          />
        ) : (
          <div className="text-slate-400 text-xs">Chưa có camera nào được chọn.</div>
        )}
      </div>
    </div>
  );
};
