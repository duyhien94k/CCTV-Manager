import React, { useEffect, useRef, useState } from "react";
import {
  Camera as CameraIcon,
  Check,
  Crosshair,
  Disc,
  GripVertical,
  Home,
  Maximize,
  Maximize2,
  Mic,
  Minimize,
  Pencil,
  Plus,
  RefreshCw,
  Search,
  Sparkles,
  Square,
  Undo2,
  Video,
  Volume2,
  VolumeX,
  X,
} from "lucide-react";
import { api } from "../api";
import type { AppSettings, Camera } from "../types";
import type { RoleCapabilities } from "../utils/permissions";
import { setupH264WebRtcTransceivers, startGo2RtcWsMse } from "../utils/go2rtcPlayer";
import { useI18n } from "../utils/i18n";

export type StreamTransport = "webrtc" | "mse" | "mjpeg" | "snapshot";

export interface StreamCellProps {
  slotIndex: number;
  camera: Camera | null;
  selected: boolean;
  go2rtcPort: number;
  go2rtcRunning: boolean;
  transport: StreamTransport;
  effectiveQuality: "sd" | "hd";
  pausedByHidden: boolean;
  roleCaps: RoleCapabilities;
  settings: AppSettings;
  heroSpanClass?: string;
  showDetailedOverlays: boolean;
  cellCount: number;
  isDropTarget?: boolean;
  isDraggingSource?: boolean;
  onStartPointerDrag: (e: React.PointerEvent) => void;
  onSelect: () => void;
  onClearSlot: () => void;
  onDoubleClick: () => void;
  onSnapshot: (cam: Camera) => void;
  onToggleRecord: (cam: Camera) => void;
  onToggleCameraQuality: (cam: Camera) => void;
  onOpenPlayback: (cam: Camera) => void;
  onQuickPtz: (cam: Camera, action: string, pan?: number, tilt?: number, zoom?: number) => void;
  onNotify: (msg: string) => void;
}

export const StreamCell: React.FC<StreamCellProps> = ({
  slotIndex,
  camera,
  selected,
  go2rtcPort,
  go2rtcRunning,
  transport,
  effectiveQuality,
  pausedByHidden,
  roleCaps,
  settings,
  heroSpanClass,
  showDetailedOverlays,
  cellCount,
  isDropTarget,
  isDraggingSource,
  onStartPointerDrag,
  onSelect,
  onClearSlot,
  onDoubleClick,
  onSnapshot,
  onToggleRecord,
  onToggleCameraQuality,
  onOpenPlayback,
  onQuickPtz,
  onNotify,
}) => {
  const cellRef = useRef<HTMLDivElement | null>(null);
  const videoRef = useRef<HTMLVideoElement | null>(null);
  const talkPcRef = useRef<RTCPeerConnection | null>(null);
  const talkStreamRef = useRef<MediaStream | null>(null);

  const [frameSrc, setFrameSrc] = useState<string>("");
  const [useVideoTag, setUseVideoTag] = useState<boolean>(true);
  const [streamState, setStreamState] = useState<"idle" | "connecting" | "live" | "error">("idle");
  const [activeProtoLabel, setActiveProtoLabel] = useState<string>("MSE");
  const [streamMeta, setStreamMeta] = useState<string>("--");
  const [muted, setMuted] = useState<boolean>(true);
  const [talkActive, setTalkActive] = useState<boolean>(false);
  const [fitMode, setFitMode] = useState<"fit" | "fill">("fit");
  const [ptzOverlay, setPtzOverlay] = useState<boolean>(false);
  const [isFullscreen, setIsFullscreen] = useState<boolean>(false);
  const [retryTick, setRetryTick] = useState(0);
  const backoffRef = useRef<number>(3000);
  const quickPtzActiveRef = useRef<boolean>(false);
  const [tileWidth, setTileWidth] = useState<number>(420);

  // Track exact tile width so the 10-button floating toolbar compacts smoothly on narrow windows (never clips!)
  useEffect(() => {
    const el = cellRef.current;
    if (!el || typeof ResizeObserver === "undefined") return;
    const update = () => setTileWidth(el.clientWidth || 420);
    update();
    const ro = new ResizeObserver(update);
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  const isTinyBar = tileWidth > 0 && tileWidth < 275;
  const isCompactBar = tileWidth > 0 && tileWidth < 345;
  const tbBtnCls = isTinyBar ? "p-1" : isCompactBar ? "p-1" : "p-1.5";
  const tbIconCls = isTinyBar ? "w-3 h-3" : isCompactBar ? "w-3 h-3" : "w-3.5 h-3.5";
  const tbTextCls = isTinyBar
    ? "px-1 py-0.5 text-[9px]"
    : isCompactBar
    ? "px-1.5 py-0.5 text-[10px]"
    : "px-2 py-1 text-[11px]";

  const streamKey = camera
    ? `${camera.id}_${effectiveQuality === "sd" ? "sub" : "main"}`
    : "";

  // Sync browser fullscreen state for this cell
  useEffect(() => {
    const onFsChange = () => {
      setIsFullscreen(document.fullscreenElement === cellRef.current);
    };
    document.addEventListener("fullscreenchange", onFsChange);
    return () => document.removeEventListener("fullscreenchange", onFsChange);
  }, []);

  // Keep <video> muted property synced cleanly
  useEffect(() => {
    if (videoRef.current) {
      videoRef.current.muted = muted;
      if (!muted) {
        videoRef.current.volume = 1.0;
        videoRef.current.play().catch(() => {});
      }
    }
  }, [muted]);

  // Stop two-way audio talkback cleanly
  const stopTalkback = () => {
    if (talkPcRef.current) {
      talkPcRef.current.close();
      talkPcRef.current = null;
    }
    if (talkStreamRef.current) {
      talkStreamRef.current.getTracks().forEach((t) => t.stop());
      talkStreamRef.current = null;
    }
    setTalkActive(false);
  };

  useEffect(() => {
    return () => stopTalkback();
  }, [camera?.id]);

  const toggleTalkback = async () => {
    if (!camera) return;
    if (talkActive) {
      stopTalkback();
      onNotify(`Đã tắt đàm thoại 2 chiều (${camera.name})`);
      return;
    }
    if (!go2rtcRunning) {
      onNotify("go2rtc chưa chạy — không thể mở đàm thoại 2 chiều");
      return;
    }
    try {
      const micStream = await navigator.mediaDevices.getUserMedia({
        audio: { echoCancellation: true, noiseSuppression: true },
        video: false,
      });
      const pc = new RTCPeerConnection({ iceServers: [] });
      micStream.getAudioTracks().forEach((track) => pc.addTrack(track, micStream));
      const offer = await pc.createOffer();
      await pc.setLocalDescription(offer);

      const res = await fetch(
        `http://127.0.0.1:${go2rtcPort}/api/webrtc?src=${encodeURIComponent(streamKey)}`,
        {
          method: "POST",
          headers: { "Content-Type": "application/sdp" },
          body: offer.sdp,
        }
      );
      if (!res.ok) {
        throw new Error(`Camera không hỗ trợ backchannel (HTTP ${res.status})`);
      }
      const answerSdp = await res.text();
      await pc.setRemoteDescription({ type: "answer", sdp: answerSdp });
      talkPcRef.current = pc;
      talkStreamRef.current = micStream;
      setTalkActive(true);
      onNotify(`Đang bật mic đàm thoại 2 chiều tới ${camera.name}`);
    } catch (e) {
      stopTalkback();
      onNotify(`Đàm thoại 2 chiều: ${String(e)}`);
    }
  };

  const toggleCellFullscreen = async () => {
    if (!cellRef.current) return;
    try {
      if (document.fullscreenElement === cellRef.current) {
        await document.exitFullscreen();
      } else {
        await cellRef.current.requestFullscreen();
      }
    } catch {
      // Fallback to 1-cell expand if fullscreen API is restricted
      onDoubleClick();
    }
  };

  // 24/7 Soft Recycle every 4 hours (staggered per slot so tiles never blink together)
  useEffect(() => {
    if (!camera || pausedByHidden) return;
    const FOUR_HOURS_MS = 4 * 60 * 60 * 1000;
    const staggerMs = (slotIndex % 16) * 6000;
    const t = setTimeout(() => {
      setRetryTick((n) => n + 1);
    }, FOUR_HOURS_MS + staggerMs);
    return () => clearTimeout(t);
  }, [camera?.id, pausedByHidden, slotIndex, retryTick]);

  // Connect real WebRTC / MSE / Non-blocking MJPEG / Snapshot via go2rtc
  useEffect(() => {
    if (!camera) {
      setStreamState("idle");
      setFrameSrc("");
      setStreamMeta("--");
      return;
    }

    // 24/7 Auto-Pause when minimized to tray / screen locked: free WebView2 GPU/RAM completely
    if (pausedByHidden) {
      setStreamState("idle");
      setStreamMeta("Tạm nghỉ (Ẩn)");
      setFrameSrc("");
      if (videoRef.current) {
        videoRef.current.pause();
        videoRef.current.srcObject = null;
        videoRef.current.removeAttribute("src");
        videoRef.current.load();
      }
      return;
    }

    let cancelled = false;
    let currentBlobUrl: string | null = null;
    let reconnectTimer: ReturnType<typeof setTimeout> | null = null;
    const abortCtrl = new AbortController();

    const scheduleReconnect = () => {
      if (cancelled || reconnectTimer) return;
      const delay = backoffRef.current;
      backoffRef.current = Math.min(30000, delay * 2);
      reconnectTimer = setTimeout(() => {
        if (!cancelled) setRetryTick((n) => n + 1);
      }, delay);
    };

    const revokeBlob = () => {
      if (currentBlobUrl) {
        URL.revokeObjectURL(currentBlobUrl);
        currentBlobUrl = null;
      }
    };

    const setNewBlob = (blob: Blob) => {
      const nextUrl = URL.createObjectURL(blob);
      revokeBlob();
      currentBlobUrl = nextUrl;
      setFrameSrc(nextUrl);
    };

    // Non-blocking JPEG frame loop for MJPEG Stream (~6 FPS) & Snapshot (2.5s)
    if (transport === "mjpeg" || transport === "snapshot" || !go2rtcRunning) {
      setUseVideoTag(false);
      setActiveProtoLabel(transport === "snapshot" ? "SNAP" : "MJPEG");
      setStreamMeta("--");
      setStreamState("connecting");
      const delayMs = transport === "mjpeg" ? 160 : 2500;
      let frameCount = 0;
      let windowStart = performance.now();

      const loop = async () => {
        while (!cancelled) {
          try {
            if (go2rtcRunning) {
              const reqCtrl = new AbortController();
              const timer = setTimeout(() => reqCtrl.abort(), 4500);
              const onOuterAbort = () => reqCtrl.abort();
              abortCtrl.signal.addEventListener("abort", onOuterAbort, { once: true });

              const res = await fetch(
                `http://127.0.0.1:${go2rtcPort}/api/frame.jpeg?src=${encodeURIComponent(
                  streamKey
                )}&t=${Date.now()}`,
                { signal: reqCtrl.signal, cache: "no-store" }
              );
              clearTimeout(timer);
              abortCtrl.signal.removeEventListener("abort", onOuterAbort);

              if (!res.ok) throw new Error(`HTTP ${res.status}`);
              const blob = await res.blob();
              if (!cancelled && blob.size > 100) {
                setNewBlob(blob);
                setStreamState("live");
                frameCount += 1;
                const elapsed = (performance.now() - windowStart) / 1000;
                if (elapsed >= 2.0) {
                  const fps = Math.max(1, Math.round(frameCount / elapsed));
                  setStreamMeta(`${fps} fps`);
                  frameCount = 0;
                  windowStart = performance.now();
                }
              } else if (!cancelled) {
                setStreamState("error");
              }
            } else {
              const b64 = await api.captureCameraSnapshot(
                camera.id,
                effectiveQuality === "sd"
              );
              if (!cancelled) {
                revokeBlob();
                setFrameSrc(b64);
                setStreamState("live");
                setStreamMeta("0.4 fps");
              }
            }
          } catch {
            if (!cancelled) setStreamState("error");
          }
          if (cancelled) break;
          await new Promise((r) => setTimeout(r, delayMs));
        }
      };

      loop();
      return () => {
        cancelled = true;
        abortCtrl.abort();
        revokeBlob();
      };
    }

    // MSE / fMP4 via go2rtc WebSocket (H.264/avc1 + AAC only, never raw HEVC in WebView2).
    // In Auto mode, also prefer WebSocket-MSE directly for HD streams so 1440p/4K H.265 cameras
    // open in ~1s with native AAC audio instead of waiting 5.5s for WebRTC black-screen fallback.
    if (transport === "mse" || (transport === "webrtc" && effectiveQuality === "hd")) {
      setUseVideoTag(true);
      setActiveProtoLabel("MSE");
      setStreamMeta("--");
      setFrameSrc("");
      setStreamState("connecting");
      const v = videoRef.current;
      let stopMse: (() => void) | null = null;
      if (v) {
        stopMse = startGo2RtcWsMse(v, go2rtcPort, streamKey, {
          onLive: () => {
            if (!cancelled) {
              backoffRef.current = 3000;
              setStreamState("live");
            }
          },
          onError: () => {
            if (!cancelled) {
              setStreamState("error");
              scheduleReconnect();
            }
          },
        });
      }
      return () => {
        cancelled = true;
        if (reconnectTimer) clearTimeout(reconnectTimer);
        if (stopMse) stopMse();
      };
    }

    // Auto (WebRTC with H.264 codec preference) + black-screen H.264 WebSocket-MSE fallback
    let pc: RTCPeerConnection | null = null;
    let blackScreenTimer: number | null = null;
    let stopFallbackMse: (() => void) | null = null;
    let fellBackToMse = false;
    setUseVideoTag(true);
    setActiveProtoLabel("WebRTC");
    setStreamMeta("--");
    setFrameSrc("");
    setStreamState("connecting");

    const switchToMseFallback = () => {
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
      setActiveProtoLabel("MSE");
      stopFallbackMse = startGo2RtcWsMse(videoRef.current, go2rtcPort, streamKey, {
        onLive: () => {
          if (!cancelled) {
            backoffRef.current = 3000;
            setStreamState("live");
          }
        },
        onError: () => {
          if (!cancelled) {
            setStreamState("error");
            scheduleReconnect();
          }
        },
      });
    };

    const startWebRTC = async () => {
      try {
        pc = new RTCPeerConnection({ iceServers: [] });
        setupH264WebRtcTransceivers(pc);
        pc.ontrack = (ev) => {
          if (!cancelled && !fellBackToMse && videoRef.current && ev.streams[0]) {
            backoffRef.current = 3000;
            videoRef.current.srcObject = ev.streams[0];
            videoRef.current.play().catch(() => {});
            setActiveProtoLabel("WebRTC");
            setStreamState("live");
            // Black-screen watchdog: if WebView2 still has no decoded video frame after 5.5s,
            // switch cleanly to H.264 WebSocket-MSE so the tile never stays black.
            if (blackScreenTimer) clearTimeout(blackScreenTimer);
            blackScreenTimer = window.setTimeout(() => {
              if (!cancelled && !fellBackToMse && videoRef.current && videoRef.current.videoWidth === 0) {
                switchToMseFallback();
              }
            }, 5500);
          }
        };
        pc.oniceconnectionstatechange = () => {
          if (cancelled || !pc || fellBackToMse) return;
          const st = pc.iceConnectionState;
          if (st === "connected" || st === "completed") {
            backoffRef.current = 3000;
          } else if (st === "disconnected" || st === "failed" || st === "closed") {
            setStreamState("error");
            scheduleReconnect();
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
        switchToMseFallback();
      }
    };
    startWebRTC();

    return () => {
      cancelled = true;
      abortCtrl.abort();
      if (blackScreenTimer) clearTimeout(blackScreenTimer);
      if (reconnectTimer) clearTimeout(reconnectTimer);
      if (stopFallbackMse) stopFallbackMse();
      if (pc) pc.close();
      if (videoRef.current) {
        videoRef.current.pause();
        videoRef.current.srcObject = null;
        videoRef.current.removeAttribute("src");
        videoRef.current.load();
      }
    };
  }, [
    camera?.id,
    streamKey,
    transport,
    go2rtcPort,
    go2rtcRunning,
    effectiveQuality,
    pausedByHidden,
    retryTick,
  ]);

  const objectFitClass = fitMode === "fill" ? "object-cover" : "object-contain";

  return (
    <div
      ref={cellRef}
      data-drop-slot={slotIndex}
      onPointerDown={(e) => {
        if (!camera || e.button !== 0) return;
        const target = e.target as HTMLElement | null;
        if (target?.closest("button, input, select, textarea")) return;
        onStartPointerDrag(e);
      }}
      onClick={onSelect}
      onDoubleClick={onDoubleClick}
      className={`relative min-h-0 min-w-0 ${
        cellCount >= 25 ? "rounded-md" : "rounded-xl"
      } overflow-hidden flex items-center justify-center transition border select-none group ${
        heroSpanClass || ""
      } ${
        camera
          ? "bg-slate-950 cursor-grab active:cursor-grabbing"
          : "bg-slate-100/80 dark:bg-slate-800/60 hover:bg-slate-100 dark:hover:bg-slate-800"
      } ${
        isDraggingSource ? "opacity-55 scale-[0.98]" : ""
      } ${
        isDropTarget
          ? "border-emerald-400 ring-2 ring-emerald-400/80 bg-emerald-500/15"
          : selected
          ? "border-blue-500 ring-2 ring-blue-500/35"
          : "border-slate-200/80 dark:border-slate-700/80"
      }`}
    >
      {!camera ? (
        cellCount >= 25 ? (
          <div className="flex items-center justify-center gap-1 text-slate-400/80 dark:text-slate-500 px-1 truncate">
            <Video className="w-3 h-3 opacity-50 shrink-0" />
            <span className="text-[9px] font-medium truncate">Ô {slotIndex + 1}</span>
          </div>
        ) : cellCount >= 9 ? (
          <div className="flex flex-col items-center justify-center gap-0.5 text-slate-400 dark:text-slate-500 px-1 text-center">
            <Video className="w-3.5 h-3.5 opacity-55 shrink-0" />
            <span className="text-[10px] font-medium truncate">Ô {slotIndex + 1}</span>
          </div>
        ) : (
          <div className="flex flex-col items-center gap-1.5 text-slate-400 dark:text-slate-500 px-2 text-center">
            <Video className="w-5 h-5 opacity-60" />
            <span className="text-[11px] font-medium">
              Ô {slotIndex + 1} · Kéo kênh từ danh sách vào đây
            </span>
          </div>
        )
      ) : (
        <>
          {useVideoTag ? (
            <video
              ref={videoRef}
              autoPlay
              muted={muted}
              playsInline
              onLoadedMetadata={(e) => {
                const v = e.currentTarget;
                if (v.videoHeight > 0) {
                  setStreamMeta(`${v.videoHeight}p`);
                }
              }}
              onPlaying={(e) => {
                setStreamState("live");
                const v = e.currentTarget;
                if (v.videoHeight > 0) {
                  setStreamMeta(`${v.videoHeight}p`);
                }
              }}
              onError={() => {
                setStreamState("error");
                setStreamMeta("--");
              }}
              className={`w-full h-full ${objectFitClass} bg-black`}
            />
          ) : (
            frameSrc && (
              <img
                src={frameSrc}
                alt={camera.name}
                onLoad={(e) => {
                  setStreamState("live");
                  if (e.currentTarget.naturalHeight > 0 && streamMeta === "--") {
                    setStreamMeta(`${e.currentTarget.naturalHeight}p`);
                  }
                }}
                onError={() => setStreamState("error")}
                className={`w-full h-full ${objectFitClass} bg-black`}
              />
            )
          )}

          {(streamState === "error" || (streamState === "connecting" && !frameSrc && !useVideoTag)) && (
            <div className="absolute inset-0 bg-slate-950/85 flex flex-col items-center justify-center text-slate-300 gap-1.5 p-3 text-center">
              <Video className="w-6 h-6 text-slate-500" />
              <div className="text-xs font-semibold">{camera.name}</div>
              <div className="text-[10px] text-slate-400">
                {streamState === "connecting"
                  ? `Đang kết nối luồng ${effectiveQuality.toUpperCase()} (${camera.ip}:${camera.port})...`
                  : `Đang chờ tín hiệu RTSP ${effectiveQuality.toUpperCase()} (${camera.ip}:${camera.port})`}
              </div>
              {streamState === "error" && (
                <button
                  onClick={(e) => {
                    e.stopPropagation();
                    setRetryTick((t) => t + 1);
                  }}
                  className="mt-1 px-2.5 py-1 rounded-lg bg-blue-600/90 hover:bg-blue-600 text-white text-[10px] font-semibold flex items-center gap-1"
                >
                  <RefreshCw className="w-3 h-3" />
                  Thử kết nối lại
                </button>
              )}
            </div>
          )}

          {/* OSD Top-Left with interactive SD/HD switch (compact on >4 grids so video never overlaps) */}
          {settings.osd_show_name && (
            <div
              style={{
                fontSize: showDetailedOverlays
                  ? `${Math.max(10, Math.min(20, settings.osd_font_size || 11))}px`
                  : cellCount >= 25
                  ? "9px"
                  : "10px",
                backgroundColor: `rgba(0, 0, 0, ${(settings.osd_bg_opacity ?? 65) / 100})`,
              }}
              className={`absolute flex items-center backdrop-blur-sm text-white font-semibold z-10 max-w-[calc(100%-12px)] ${
                showDetailedOverlays
                  ? "top-2 left-2 gap-1.5 px-2.5 py-0.5 rounded-lg"
                  : "top-1 left-1 gap-1 px-1.5 py-0 rounded"
              }`}
            >
              <span
                className={`${showDetailedOverlays ? "w-1.5 h-1.5" : "w-1 h-1"} rounded-full shrink-0 ${
                  streamState === "live"
                    ? "bg-emerald-400"
                    : camera.status === "online"
                    ? "bg-sky-400"
                    : "bg-amber-400"
                }`}
              />
              <span className="truncate">{camera.name}</span>
              {(showDetailedOverlays || cellCount < 25) && (
                <button
                  onClick={(e) => {
                    e.stopPropagation();
                    onToggleCameraQuality(camera);
                  }}
                  title="Nhấn để chuyển nhanh giữa luồng SD (Sub) và HD (Main)"
                  className={`px-1 rounded text-[8.5px] font-bold uppercase transition shrink-0 ${
                    effectiveQuality === "hd"
                      ? "bg-blue-500/90 hover:bg-blue-500 text-white"
                      : "bg-slate-600/90 hover:bg-slate-500 text-sky-200"
                  }`}
                >
                  {effectiveQuality.toUpperCase()}
                </button>
              )}
            </div>
          )}

          {/* Recording / Talkback badges Top-Right */}
          <div className="absolute top-2 right-2 flex items-center gap-1.5 z-10">
            {talkActive && (
              <div className="flex items-center gap-1 px-1.5 py-0.5 rounded-md bg-blue-600/90 text-white text-[9px] font-bold">
                <Mic className="w-2.5 h-2.5 animate-pulse" />
                MIC
              </div>
            )}
            {camera.recording_mode !== "off" && (
              <div className="flex items-center gap-1 px-1.5 py-0.5 rounded-md bg-rose-600/90 text-white text-[9px] font-bold">
                <span className="w-1.5 h-1.5 rounded-full bg-white animate-pulse" />
                REC
              </div>
            )}
          </div>

          {/* Interactive On-Screen PTZ Overlay (toggled by Crosshair button — balanced symmetric 3-col grid) */}
          {ptzOverlay && (
            <div
              onClick={(e) => e.stopPropagation()}
              onPointerDown={(e) => e.stopPropagation()}
              className="absolute inset-0 pointer-events-none flex items-center justify-center z-20"
            >
              <div className="pointer-events-auto w-[166px] bg-slate-950/80 backdrop-blur-md border border-white/15 rounded-2xl p-2.5 shadow-2xl">
                <div className="grid grid-cols-3 gap-1.5">
                  {[
                    { lbl: "↖", pan: -1, tilt: 1 },
                    { lbl: "↑", pan: 0, tilt: 1 },
                    { lbl: "↗", pan: 1, tilt: 1 },
                    { lbl: "←", pan: -1, tilt: 0 },
                    { lbl: "■", pan: 0, tilt: 0, stop: true },
                    { lbl: "→", pan: 1, tilt: 0 },
                    { lbl: "↙", pan: -1, tilt: -1 },
                    { lbl: "↓", pan: 0, tilt: -1 },
                    { lbl: "↘", pan: 1, tilt: -1 },
                  ].map((b, i) => (
                    <button
                      key={i}
                      type="button"
                      onPointerDown={(e) => {
                        e.stopPropagation();
                        if (b.stop) {
                          quickPtzActiveRef.current = false;
                          onQuickPtz(camera, "stop");
                        } else {
                          quickPtzActiveRef.current = true;
                          onQuickPtz(camera, "move", b.pan, b.tilt, 0);
                        }
                      }}
                      onPointerUp={(e) => {
                        e.stopPropagation();
                        if (!b.stop && quickPtzActiveRef.current) {
                          quickPtzActiveRef.current = false;
                          onQuickPtz(camera, "stop");
                        }
                      }}
                      onPointerLeave={() => {
                        if (!b.stop && quickPtzActiveRef.current) {
                          quickPtzActiveRef.current = false;
                          onQuickPtz(camera, "stop");
                        }
                      }}
                      onPointerCancel={() => {
                        if (!b.stop && quickPtzActiveRef.current) {
                          quickPtzActiveRef.current = false;
                          onQuickPtz(camera, "stop");
                        }
                      }}
                      className={`w-full h-9 rounded-xl text-sm font-bold flex items-center justify-center transition ${
                        b.stop
                          ? "bg-blue-600 hover:bg-blue-500 active:scale-95 text-white shadow-md shadow-blue-600/30"
                          : "bg-white/10 hover:bg-white/25 active:bg-blue-500/80 text-white"
                      }`}
                    >
                      {b.lbl}
                    </button>
                  ))}
                </div>
                <div className="grid grid-cols-3 gap-1.5 mt-1.5">
                  <button
                    type="button"
                    onPointerDown={(e) => {
                      e.stopPropagation();
                      quickPtzActiveRef.current = true;
                      onQuickPtz(camera, "move", 0, 0, -1);
                    }}
                    onPointerUp={(e) => {
                      e.stopPropagation();
                      if (quickPtzActiveRef.current) {
                        quickPtzActiveRef.current = false;
                        onQuickPtz(camera, "stop");
                      }
                    }}
                    onPointerLeave={() => {
                      if (quickPtzActiveRef.current) {
                        quickPtzActiveRef.current = false;
                        onQuickPtz(camera, "stop");
                      }
                    }}
                    className="h-7 rounded-lg bg-white/10 hover:bg-white/25 active:bg-blue-500/80 text-white text-[10px] font-bold flex items-center justify-center transition"
                  >
                    Zoom −
                  </button>
                  <button
                    type="button"
                    onClick={(e) => {
                      e.stopPropagation();
                      onQuickPtz(camera, "home");
                    }}
                    className="h-7 rounded-lg bg-white/10 hover:bg-white/25 active:bg-blue-500/80 text-white text-[10px] font-bold flex items-center justify-center transition"
                    title="Về vị trí Home"
                  >
                    Home
                  </button>
                  <button
                    type="button"
                    onPointerDown={(e) => {
                      e.stopPropagation();
                      quickPtzActiveRef.current = true;
                      onQuickPtz(camera, "move", 0, 0, 1);
                    }}
                    onPointerUp={(e) => {
                      e.stopPropagation();
                      if (quickPtzActiveRef.current) {
                        quickPtzActiveRef.current = false;
                        onQuickPtz(camera, "stop");
                      }
                    }}
                    onPointerLeave={() => {
                      if (quickPtzActiveRef.current) {
                        quickPtzActiveRef.current = false;
                        onQuickPtz(camera, "stop");
                      }
                    }}
                    className="h-7 rounded-lg bg-white/10 hover:bg-white/25 active:bg-blue-500/80 text-white text-[10px] font-bold flex items-center justify-center transition"
                  >
                    Zoom +
                  </button>
                </div>
              </div>
            </div>
          )}

          {/* Bottom-Left Transport & Live Stats Pill — ONLY on <=4 grids or Slot 1 of 1+5/7/12; auto-fades when toolbar appears so they never overlap */}
          {showDetailedOverlays && settings.osd_show_status && (
            <div
              className={`absolute bottom-2.5 left-2.5 z-10 px-2.5 py-0.5 rounded-full bg-slate-900/75 border border-white/10 backdrop-blur-md text-[10px] font-bold text-slate-200 tracking-wide transition-opacity duration-150 pointer-events-none ${
                talkActive || ptzOverlay || !muted
                  ? "opacity-0"
                  : "opacity-100 group-hover:opacity-0"
              }`}
            >
              {activeProtoLabel} · {streamMeta}
            </div>
          )}

          {/* Bottom-Center Floating Glass Pill Toolbar — ONLY shown on <=4 grids or Slot 1 of 1+5 / 1+7 / 1+12; auto-scales cleanly on narrow tiles */}
          {showDetailedOverlays && (
          <div
            onClick={(e) => e.stopPropagation()}
            className={`absolute bottom-1.5 left-1/2 -translate-x-1/2 z-20 max-w-[calc(100%-8px)] overflow-x-auto no-scrollbar transition-opacity duration-150 flex items-center rounded-full bg-slate-950/85 border border-white/15 backdrop-blur-md shadow-xl ${
              isTinyBar
                ? "px-1 py-0.5 gap-0"
                : isCompactBar
                ? "px-1.5 py-0.5 gap-0"
                : "px-2.5 py-1 gap-0.5"
            } ${
              talkActive || ptzOverlay || !muted
                ? "opacity-100"
                : "opacity-0 group-hover:opacity-100 focus-within:opacity-100"
            }`}
          >
            {/* 1. Snapshot */}
            <button
              onClick={() => onSnapshot(camera)}
              title="Chụp ảnh nhanh"
              className={`${tbBtnCls} rounded-full hover:bg-white/15 text-slate-100 transition shrink-0`}
            >
              <CameraIcon className={tbIconCls} />
            </button>

            {/* 2. Manual Record (Admin only) */}
            {roleCaps.canRecord && (
              <button
                onClick={() => onToggleRecord(camera)}
                title={camera.recording_mode !== "off" ? "Dừng ghi hình" : "Bắt đầu ghi hình"}
                className={`${tbBtnCls} rounded-full hover:bg-white/15 transition shrink-0 ${
                  camera.recording_mode !== "off"
                    ? "text-rose-400 bg-rose-500/20"
                    : "text-slate-100"
                }`}
              >
                <Disc className={`${tbIconCls} ${camera.recording_mode !== "off" ? "animate-pulse" : ""}`} />
              </button>
            )}

            {/* 3. Mute / Unmute Audio */}
            <button
              onClick={() => setMuted((m) => !m)}
              title={muted ? "Bật âm thanh luồng" : "Tắt âm thanh"}
              className={`${tbBtnCls} rounded-full hover:bg-white/15 transition shrink-0 ${
                !muted ? "text-emerald-400 bg-emerald-500/20" : "text-slate-100"
              }`}
            >
              {muted ? <VolumeX className={tbIconCls} /> : <Volume2 className={tbIconCls} />}
            </button>

            {/* 4. Two-Way Audio Talkback (Manager / Admin) */}
            {roleCaps.canTalkback && (
              <button
                onClick={toggleTalkback}
                title={talkActive ? "Đang bật mic — nhấn để tắt đàm thoại 2 chiều" : "Bật mic đàm thoại 2 chiều"}
                className={`${tbBtnCls} rounded-full hover:bg-white/15 transition shrink-0 ${
                  talkActive ? "text-blue-400 bg-blue-500/25" : "text-slate-100"
                }`}
              >
                <Mic className={`${tbIconCls} ${talkActive ? "animate-pulse" : ""}`} />
              </button>
            )}

            {/* 5. SUB / HD Stream Toggle */}
            <button
              onClick={() => onToggleCameraQuality(camera)}
              title="Chuyển nhanh luồng SUB (SD) ↔ HD (Main)"
              className={`${tbTextCls} rounded-full font-extrabold tracking-wide transition hover:bg-white/15 shrink-0 ${
                effectiveQuality === "hd" ? "text-sky-300" : "text-slate-100"
              }`}
            >
              {effectiveQuality === "hd" ? "HD" : "SUB"}
            </button>

            {/* 5b. Native GPU H.265 Player (mpv, 0% transcode — visible when Hướng 2 enabled) */}
            {settings.hevc_mode === "native_mpv" && (
              <button
                onClick={() => {
                  api
                    .openNativeMpvPlayer(camera.id, effectiveQuality)
                    .then((msg) => onNotify(msg))
                    .catch((e) => onNotify(String(e)));
                }}
                title="Mở cửa sổ Native GPU (mpv · Giải mã cứng H.265/4K 0% chuyển mã)"
                className={`${tbTextCls} rounded-full font-extrabold tracking-wide text-emerald-300 hover:bg-emerald-500/25 transition shrink-0`}
              >
                MPV
              </button>
            )}

            {/* 6. FIT / FILL Aspect Toggle */}
            <button
              onClick={() => setFitMode((f) => (f === "fit" ? "fill" : "fit"))}
              title={fitMode === "fit" ? "Đang FIT (giữ tỷ lệ) — nhấn để FILL lấp đầy khung" : "Đang FILL — nhấn để FIT giữ tỷ lệ"}
              className={`${tbTextCls} rounded-full font-extrabold tracking-wide transition hover:bg-white/15 shrink-0 ${
                fitMode === "fill" ? "text-amber-300" : "text-slate-100"
              }`}
            >
              {fitMode === "fill" ? "FILL" : "FIT"}
            </button>

            {/* 7. Instant Playback / Replay (Manager / Admin) */}
            {roleCaps.canPlayback && (
              <button
                onClick={() => onOpenPlayback(camera)}
                title="Xem lại nhanh lịch sử ghi hình của camera này"
                className={`${tbBtnCls} rounded-full hover:bg-white/15 text-slate-100 transition shrink-0`}
              >
                <Undo2 className={tbIconCls} />
              </button>
            )}

            {/* 8. On-Screen PTZ Control Overlay (Manager / Admin) */}
            {roleCaps.canPtz && (
              <button
                onClick={() => {
                  onSelect();
                  setPtzOverlay((v) => !v);
                }}
                title="Bật / tắt điều khiển PTZ trực tiếp trên khung hình"
                className={`${tbBtnCls} rounded-full hover:bg-white/15 transition shrink-0 ${
                  ptzOverlay ? "text-blue-400 bg-blue-500/25" : "text-slate-100"
                }`}
              >
                <Crosshair className={tbIconCls} />
              </button>
            )}

            {/* 9. Fullscreen Cell */}
            {settings.osd_show_fullscreen !== false && (
              <button
                onClick={toggleCellFullscreen}
                title={isFullscreen ? "Thoát toàn màn hình" : "Phóng to toàn màn hình ô này"}
                className={`${tbBtnCls} rounded-full hover:bg-white/15 text-slate-100 transition shrink-0`}
              >
                {isFullscreen ? (
                  <Minimize className={tbIconCls} />
                ) : (
                  <Maximize className={tbIconCls} />
                )}
              </button>
            )}

            {/* 10. Close / Clear Slot */}
            <button
              onClick={onClearSlot}
              title="Đóng camera khỏi ô này"
              className={`${tbBtnCls} rounded-full hover:bg-rose-500/80 text-slate-100 transition shrink-0`}
            >
              <X className={tbIconCls} />
            </button>
          </div>
          )}
        </>
      )}
    </div>
  );
};

