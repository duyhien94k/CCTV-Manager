import React, { useEffect, useMemo, useRef, useState } from "react";
import {
  ArrowDown,
  ArrowUp,
  Camera as CameraIcon,
  Check,
  ChevronLeft,
  ChevronRight,
  Crosshair,
  Disc,
  GripVertical,
  Home,
  Maximize,
  Maximize2,
  Mic,
  Minimize,
  Monitor,
  PanelRight,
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
import type { AppSettings, Camera, GridLayoutId, SecurityEvent, SystemStats } from "../types";
import type { RoleCapabilities } from "../utils/permissions";
import { setupH264WebRtcTransceivers, startGo2RtcWsMse } from "../utils/go2rtcPlayer";
import { useI18n } from "../utils/i18n";

interface LiveViewProps {
  cameras: Camera[];
  stats: SystemStats | null;
  layout: GridLayoutId;
  onChangeLayout: (l: GridLayoutId) => void;
  ecoMode: boolean;
  autoTour: boolean;
  tourInterval: number;
  settings: AppSettings;
  roleCaps: RoleCapabilities;
  sidebarCollapsed: boolean;
  onScanLan: () => void;
  onAddCamera: () => void;
  onOpenPlayback: (cam: Camera) => void;
  onRefresh: () => void;
  onNotify: (msg: string) => void;
}

type StreamTransport = "webrtc" | "mse" | "mjpeg" | "snapshot";
type QualityMode = "auto" | "sd" | "hd";

const LAYOUT_COUNTS: Record<GridLayoutId, number> = {
  "1": 1,
  "4": 4,
  "1+5": 6,
  "1+7": 8,
  "9": 9,
  "1+12": 13,
  "16": 16,
  "25": 25,
  "35": 35,
  "64": 64,
};

interface StreamCellProps {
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

const StreamCell: React.FC<StreamCellProps> = ({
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

export const LiveView: React.FC<LiveViewProps> = ({
  cameras,
  stats,
  layout,
  onChangeLayout,
  ecoMode,
  autoTour,
  tourInterval,
  settings,
  roleCaps,
  sidebarCollapsed,
  onScanLan,
  onAddCamera,
  onOpenPlayback,
  onRefresh,
  onNotify,
}) => {
  const { t } = useI18n();
  const [search, setSearch] = useState("");
  const [filter, setFilter] = useState<"all" | "online" | "offline" | "rec">("all");
  const [rightPanelOpen, setRightPanelOpen] = useState(true);
  const [transport, setTransport] = useState<StreamTransport>("webrtc");
  const [qualityMode, setQualityMode] = useState<QualityMode>("auto");
  const [page, setPage] = useState(0);
  const [slotMap, setSlotMap] = useState<Record<number, string>>({});
  const [selectedSlot, setSelectedSlot] = useState<number>(0);
  const [rightTab, setRightTab] = useState<"ptz" | "ai" | "playback">("ptz");
  const [pausedByHidden, setPausedByHidden] = useState<boolean>(false);
  const [camOrder, setCamOrder] = useState<string[]>(() => {
    try {
      const raw = localStorage.getItem("cctv_camera_order_v1");
      const parsed = raw ? JSON.parse(raw) : [];
      return Array.isArray(parsed) ? parsed.filter((x): x is string => typeof x === "string") : [];
    } catch {
      return [];
    }
  });
  const [editingCamId, setEditingCamId] = useState<string | null>(null);
  const [editingName, setEditingName] = useState<string>("");
  const prevLayoutRef = useRef<GridLayoutId>("4");
  const suppressClickUntilRef = useRef<number>(0);

  interface PointerDragState {
    kind: "slot" | "channel";
    fromSlot: number | null;
    camId: string;
    label: string;
    startX: number;
    startY: number;
    x: number;
    y: number;
    active: boolean;
    hoverSlot: number | null;
    hoverChannelId: string | null;
  }
  const [pointerDrag, setPointerDrag] = useState<PointerDragState | null>(null);
  const pointerDragRef = useRef<PointerDragState | null>(null);
  const dropActionsRef = useRef<{
    onDropSlot: (fromSlot: number | null, cid: string, targetSlot: number) => void;
    onReorderChannel: (fromId: string, toId: string) => void;
  }>({
    onDropSlot: () => {},
    onReorderChannel: () => {},
  });

  const startPointerDrag = (
    e: React.PointerEvent,
    kind: "slot" | "channel",
    fromSlot: number | null,
    cam: Camera
  ) => {
    const init: PointerDragState = {
      kind,
      fromSlot,
      camId: cam.id,
      label: cam.name,
      startX: e.clientX,
      startY: e.clientY,
      x: e.clientX,
      y: e.clientY,
      active: false,
      hoverSlot: null,
      hoverChannelId: null,
    };
    pointerDragRef.current = init;
    setPointerDrag(init);
  };

  useEffect(() => {
    if (!pointerDrag) return;
    const onMove = (e: PointerEvent) => {
      const cur = pointerDragRef.current;
      if (!cur) return;
      const dist = Math.hypot(e.clientX - cur.startX, e.clientY - cur.startY);
      if (!cur.active && dist < 6) return;

      const els = document.elementsFromPoint(e.clientX, e.clientY);
      let hoverSlot: number | null = null;
      let hoverChannelId: string | null = null;
      for (const el of els) {
        const slotEl = (el as HTMLElement).closest?.("[data-drop-slot]") as HTMLElement | null;
        if (slotEl) {
          const raw = slotEl.getAttribute("data-drop-slot");
          if (raw !== null && !Number.isNaN(Number(raw))) {
            hoverSlot = Number(raw);
            break;
          }
        }
        const chEl = (el as HTMLElement).closest?.("[data-drop-channel]") as HTMLElement | null;
        if (chEl) {
          const raw = chEl.getAttribute("data-drop-channel");
          if (raw) {
            hoverChannelId = raw;
            break;
          }
        }
      }

      const next: PointerDragState = {
        ...cur,
        active: true,
        x: e.clientX,
        y: e.clientY,
        hoverSlot,
        hoverChannelId,
      };
      pointerDragRef.current = next;
      setPointerDrag(next);
    };

    const onUp = () => {
      const cur = pointerDragRef.current;
      pointerDragRef.current = null;
      setPointerDrag(null);
      if (!cur || !cur.active) return;

      suppressClickUntilRef.current = Date.now() + 260;
      if (cur.hoverSlot !== null) {
        dropActionsRef.current.onDropSlot(cur.fromSlot, cur.camId, cur.hoverSlot);
      } else if (cur.hoverChannelId && cur.hoverChannelId !== cur.camId) {
        dropActionsRef.current.onReorderChannel(cur.camId, cur.hoverChannelId);
      }
    };

    window.addEventListener("pointermove", onMove, true);
    window.addEventListener("pointerup", onUp, true);
    window.addEventListener("pointercancel", onUp, true);
    return () => {
      window.removeEventListener("pointermove", onMove, true);
      window.removeEventListener("pointerup", onUp, true);
      window.removeEventListener("pointercancel", onUp, true);
    };
  }, [Boolean(pointerDrag)]);

  const orderedCameras = useMemo(() => {
    if (camOrder.length === 0) return cameras;
    const rank = new Map<string, number>();
    camOrder.forEach((id, i) => rank.set(id, i));
    return [...cameras].sort((a, b) => {
      const ra = rank.has(a.id) ? rank.get(a.id)! : 99999;
      const rb = rank.has(b.id) ? rank.get(b.id)! : 99999;
      return ra - rb;
    });
  }, [cameras, camOrder]);

  const applyCameraOrder = (nextIds: string[], rebuildPageSlots = true) => {
    setCamOrder(nextIds);
    try {
      localStorage.setItem("cctv_camera_order_v1", JSON.stringify(nextIds));
    } catch {}
    if (rebuildPageSlots) {
      const start = page * LAYOUT_COUNTS[layout];
      const nextMap: Record<number, string> = {};
      for (let i = 0; i < LAYOUT_COUNTS[layout]; i++) {
        if (nextIds[start + i]) {
          nextMap[i] = nextIds[start + i];
        }
      }
      setSlotMap(nextMap);
    }
  };

  const handleReorderChannelList = (fromCamId: string, toCamId: string) => {
    if (!fromCamId || !toCamId || fromCamId === toCamId) return;
    const ids = orderedCameras.map((c) => c.id);
    const fromIdx = ids.indexOf(fromCamId);
    const toIdx = ids.indexOf(toCamId);
    if (fromIdx < 0 || toIdx < 0) return;
    const nextIds = [...ids];
    const [moved] = nextIds.splice(fromIdx, 1);
    nextIds.splice(toIdx, 0, moved);
    applyCameraOrder(nextIds, true);
    onNotify("Đã thay đổi thứ tự kênh camera");
  };

  const handleShiftChannel = (camId: string, delta: -1 | 1) => {
    const ids = orderedCameras.map((c) => c.id);
    const idx = ids.indexOf(camId);
    const target = idx + delta;
    if (idx < 0 || target < 0 || target >= ids.length) return;
    const nextIds = [...ids];
    [nextIds[idx], nextIds[target]] = [nextIds[target], nextIds[idx]];
    applyCameraOrder(nextIds, true);
  };

  const handleDropSlotOrCamera = (
    fromSlot: number | null,
    droppedCamId: string,
    targetSlot: number
  ) => {
    if (fromSlot !== null) {
      if (fromSlot === targetSlot) return;
      setSlotMap((prev) => {
        const next = { ...prev };
        const srcCam = prev[fromSlot];
        const dstCam = prev[targetSlot];
        if (!srcCam) return prev;
        next[targetSlot] = srcCam;
        if (dstCam) {
          next[fromSlot] = dstCam;
        } else {
          delete next[fromSlot];
        }
        // Persist swapped order when both cameras exist in orderedCameras
        if (dstCam) {
          const ids = orderedCameras.map((c) => c.id);
          const iA = ids.indexOf(srcCam);
          const iB = ids.indexOf(dstCam);
          if (iA >= 0 && iB >= 0) {
            const nextIds = [...ids];
            [nextIds[iA], nextIds[iB]] = [nextIds[iB], nextIds[iA]];
            setCamOrder(nextIds);
            try {
              localStorage.setItem("cctv_camera_order_v1", JSON.stringify(nextIds));
            } catch {}
          }
        }
        return next;
      });
      setSelectedSlot(targetSlot);
      onNotify(`Đã chuyển vị trí sang Ô ${targetSlot + 1}`);
      return;
    }

    // Dragged from left channel list into targetSlot (swap if already shown on this page)
    setSlotMap((prev) => {
      const next = { ...prev };
      const existingSlotEntry = Object.entries(prev).find(([, cid]) => cid === droppedCamId);
      const prevAtTarget = prev[targetSlot];
      next[targetSlot] = droppedCamId;
      if (existingSlotEntry && Number(existingSlotEntry[0]) !== targetSlot) {
        const oldIdx = Number(existingSlotEntry[0]);
        if (prevAtTarget) {
          next[oldIdx] = prevAtTarget;
        } else {
          delete next[oldIdx];
        }
      }
      return next;
    });
    setSelectedSlot(targetSlot);
  };

  dropActionsRef.current = {
    onDropSlot: handleDropSlotOrCamera,
    onReorderChannel: handleReorderChannelList,
  };

  const startInlineRename = (cam: Camera) => {
    setEditingCamId(cam.id);
    setEditingName(cam.name);
  };

  const commitInlineRename = async () => {
    if (!editingCamId) return;
    const cam = cameras.find((c) => c.id === editingCamId);
    const trimmed = editingName.trim();
    setEditingCamId(null);
    if (!cam || !trimmed || trimmed === cam.name) return;
    try {
      await api.saveCamera({ ...cam, name: trimmed });
      onRefresh();
      onNotify(`Đã đổi tên camera thành "${trimmed}"`);
    } catch (e) {
      onNotify(`Lỗi đổi tên camera: ${e}`);
    }
  };

  // Auto-pause Live Wall decoding 5s after minimizing to tray / screen lock (24/7 GPU/RAM saver)
  useEffect(() => {
    let timer: ReturnType<typeof setTimeout> | null = null;
    const onVis = () => {
      if (timer) {
        clearTimeout(timer);
        timer = null;
      }
      if (document.hidden) {
        timer = setTimeout(() => setPausedByHidden(true), 5000);
      } else {
        setPausedByHidden(false);
      }
    };
    document.addEventListener("visibilitychange", onVis);
    return () => {
      if (timer) clearTimeout(timer);
      document.removeEventListener("visibilitychange", onVis);
    };
  }, []);

  // PTZ state
  const [ptzSpeed, setPtzSpeed] = useState(3);
  const [zoomVal, setZoomVal] = useState(50);
  const [selectedPreset, setSelectedPreset] = useState("1");
  const [patrolEnabled, setPatrolEnabled] = useState(false);
  const [patrolPresets, setPatrolPresets] = useState("1,2,3");
  const [patrolSec, setPatrolSec] = useState(8);
  const [recentEvents, setRecentEvents] = useState<SecurityEvent[]>([]);
  const ptzMovingRef = useRef<{
    active: boolean;
    startedAt: number;
    movePromise: Promise<void> | null;
    camId: string | null;
  }>({
    active: false,
    startedAt: 0,
    movePromise: null,
    camId: null,
  });

  const cellCount = LAYOUT_COUNTS[layout];
  const totalPages = Math.max(1, Math.ceil(Math.max(cameras.length, 1) / cellCount));

  // Auto-fill slots with ordered cameras on first load, order change, or page change
  useEffect(() => {
    setSlotMap((prev) => {
      const next = { ...prev };
      const start = page * cellCount;
      const validIds = new Set(orderedCameras.map((c) => c.id));
      for (const k of Object.keys(next)) {
        if (!validIds.has(next[Number(k)])) delete next[Number(k)];
      }
      for (let i = 0; i < cellCount; i++) {
        if (!next[i] && orderedCameras[start + i]) {
          next[i] = orderedCameras[start + i].id;
        }
      }
      return next;
    });
  }, [orderedCameras, page, cellCount]);

  // Keyboard shortcuts 1–9 (and 0 for 64-cell 8x8) for instant Live Wall layout switching
  useEffect(() => {
    const HOTKEY_LAYOUTS: Record<string, GridLayoutId> = {
      "1": "1",
      "2": "4",
      "3": "1+5",
      "4": "1+7",
      "5": "9",
      "6": "1+12",
      "7": "16",
      "8": "25",
      "9": "35",
      "0": "64",
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.ctrlKey || e.altKey || e.metaKey) return;
      const tag = (e.target as HTMLElement | null)?.tagName?.toLowerCase();
      if (tag === "input" || tag === "textarea" || tag === "select") return;
      const nextLayout = HOTKEY_LAYOUTS[e.key];
      if (nextLayout) {
        e.preventDefault();
        onChangeLayout(nextLayout);
        onNotify(`Phím tắt [${e.key}]: Chuyển bố cục lưới ${nextLayout} ô`);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [onChangeLayout, onNotify]);

  // Auto-tour pagination timer
  useEffect(() => {
    if (!autoTour || totalPages <= 1) return;
    const iv = setInterval(() => {
      setPage((p) => {
        const nextP = (p + 1) % totalPages;
        setSlotMap({});
        return nextP;
      });
    }, tourInterval * 1000);
    return () => clearInterval(iv);
  }, [autoTour, tourInterval, totalPages]);

  const filteredCameras = useMemo(() => {
    const q = search.trim().toLowerCase();
    return orderedCameras.filter((c) => {
      if (filter === "online" && c.status !== "online") return false;
      if (filter === "offline" && c.status === "online") return false;
      if (filter === "rec" && c.recording_mode === "off") return false;
      if (!q) return true;
      return (
        c.name.toLowerCase().includes(q) ||
        c.ip.toLowerCase().includes(q) ||
        c.brand.toLowerCase().includes(q)
      );
    });
  }, [orderedCameras, search, filter]);

  const selectedCamera = useMemo(() => {
    const cid = slotMap[selectedSlot];
    return cameras.find((c) => c.id === cid) || null;
  }, [cameras, slotMap, selectedSlot]);

  useEffect(() => {
    if (rightTab === "ai" && selectedCamera) {
      api
        .listEvents(undefined, undefined, selectedCamera.id)
        .then(setRecentEvents)
        .catch(() => {});
    }
  }, [rightTab, selectedCamera?.id]);

  const gridClass = useMemo(() => {
    switch (layout) {
      case "1":
        return "grid-cols-1 grid-rows-1";
      case "4":
        return "grid-cols-2 grid-rows-2";
      case "1+5":
        return "grid-cols-3 grid-rows-3";
      case "1+7":
        return "grid-cols-4 grid-rows-4";
      case "9":
        return "grid-cols-3 grid-rows-3";
      case "1+12":
        return "grid-cols-4 grid-rows-4";
      case "16":
        return "grid-cols-4 grid-rows-4";
      case "25":
        return "grid-cols-5 grid-rows-5";
      case "35":
        return "grid-cols-7 grid-rows-5";
      case "64":
        return "grid-cols-8 grid-rows-8";
    }
  }, [layout]);

  const sendPtz = async (
    action: string,
    pan = 0,
    tilt = 0,
    zoom = 0,
    preset?: string,
    silent = false
  ) => {
    if (!selectedCamera) {
      onNotify("Hãy chọn một ô camera trước khi điều khiển PTZ");
      return;
    }
    try {
      const msg = await api.controlPtz({
        camera_id: selectedCamera.id,
        action,
        pan,
        tilt,
        zoom,
        speed: ptzSpeed / 5,
        preset,
      });
      if (!silent) onNotify(msg);
    } catch (e) {
      onNotify(String(e));
    }
  };

  const startPtzMoveForCamera = (cam: Camera, pan: number, tilt: number, zoom = 0) => {
    const movePromise = api
      .controlPtz({
        camera_id: cam.id,
        action: "move",
        pan,
        tilt,
        zoom,
        speed: ptzSpeed / 5,
      })
      .then(() => {})
      .catch((e) => {
        onNotify(String(e));
      });
    ptzMovingRef.current = {
      active: true,
      startedAt: Date.now(),
      movePromise,
      camId: cam.id,
    };
  };

  const stopPtzMoveForCamera = (explicitCamId?: string) => {
    const cur = ptzMovingRef.current;
    const targetId = explicitCamId || cur.camId || selectedCamera?.id;
    if (!cur.active && !explicitCamId) return;
    cur.active = false;
    const inflight = cur.movePromise;
    cur.movePromise = null;
    if (!targetId) return;

    const dispatchStop = async () => {
      if (inflight) {
        await inflight;
      }
      const elapsed = Date.now() - cur.startedAt;
      const waitMore = Math.max(0, 320 - elapsed);
      if (waitMore > 0) {
        await new Promise((r) => setTimeout(r, waitMore));
      }
      await api
        .controlPtz({
          camera_id: targetId,
          action: "stop",
          pan: 0,
          tilt: 0,
          zoom: 0,
          speed: ptzSpeed / 5,
        })
        .catch(() => {});
    };
    void dispatchStop();
  };

  const startPtzMove = (pan: number, tilt: number, zoom = 0) => {
    if (!selectedCamera) {
      onNotify("Hãy chọn một ô camera trước khi điều khiển PTZ");
      return;
    }
    startPtzMoveForCamera(selectedCamera, pan, tilt, zoom);
  };

  const stopPtzMove = () => {
    if (!ptzMovingRef.current.active) return;
    stopPtzMoveForCamera();
  };

  const handleSnapshot = async (cam: Camera) => {
    try {
      const dataUrl = await api.captureCameraSnapshot(cam.id, ecoMode);
      const a = document.createElement("a");
      a.href = dataUrl;
      a.download = `${cam.name.replace(/\s+/g, "_")}_${Date.now()}.jpg`;
      a.click();
      onNotify(`Đã chụp khung hình từ ${cam.name}`);
    } catch (e) {
      onNotify(`Lỗi chụp ảnh: ${e}`);
    }
  };

  const handleToggleRecord = async (cam: Camera) => {
    const nextMode = cam.recording_mode === "off" ? "24x7" : "off";
    try {
      const msg = await api.setCameraRecording(cam.id, nextMode);
      onNotify(`${cam.name}: ${msg}`);
      onRefresh();
    } catch (e) {
      onNotify(`Lỗi ghi hình: ${e}`);
    }
  };

  const handleToggleCameraQuality = async (cam: Camera) => {
    const nextProfile = cam.stream_profile === "main" ? "sub" : "main";
    if (qualityMode !== "auto") {
      setQualityMode("auto");
    }
    try {
      await api.saveCamera({ ...cam, stream_profile: nextProfile });
      onRefresh();
      onNotify(`${cam.name}: đã chuyển sang luồng ${nextProfile === "main" ? "HD (Main)" : "SD (Sub)"}`);
    } catch (e) {
      onNotify(`Lỗi đổi luồng: ${e}`);
    }
  };

  const resolveCellQuality = (cam: Camera | null, isHero = false): "sd" | "hd" => {
    if (qualityMode === "sd") return "sd";
    if (qualityMode === "hd") return "hd";
    // In 24/7 Eco Mode: force SD zero-copy passthrough on multi-cell grids (allow HD only on 1-cell zoom or Hero)
    if (ecoMode && cellCount > 1 && !isHero) return "sd";
    if (cellCount > 4 && !isHero) return "sd";
    return cam?.stream_profile === "main" ? "hd" : "sd";
  };

  const resolveCellTransport = (isHero = false): StreamTransport => {
    // On massive grids (25/35/64) with Eco Mode ON, use low-CPU snapshot for small non-hero cells
    if (ecoMode && cellCount >= 25 && !isHero && (transport === "webrtc" || transport === "mse")) {
      return "snapshot";
    }
    return transport;
  };

  const handleAnalyzeGemini = async () => {
    if (!selectedCamera) return;
    onNotify(`Đang gửi khung hình ${selectedCamera.name} cho Gemini AI...`);
    try {
      let snap: string | null = null;
      try {
        snap = await api.captureCameraSnapshot(selectedCamera.id, true);
      } catch {
        snap = null;
      }
      const ev = await api.analyzeCameraGemini(selectedCamera.id, snap);
      setRecentEvents((prev) => [ev, ...prev]);
      onNotify("Gemini AI đã phân tích xong sự kiện!");
    } catch (e) {
      onNotify(String(e));
    }
  };

  return (
    <div className="h-full flex gap-2.5 p-2.5 overflow-hidden">
      {/* Left: Device & Channel Tree */}
      {!sidebarCollapsed && (
        <div className="w-[212px] xl:w-[238px] shrink-0 glass-card p-3 flex flex-col overflow-hidden">
          <div className="flex items-center justify-between mb-2.5">
            <h3 className="text-xs font-bold text-slate-800 dark:text-slate-100 whitespace-nowrap">
              {t("live.devices_channels", "Thiết bị & Kênh")}
            </h3>
            <span className="px-2 py-0.5 rounded-full bg-emerald-50 dark:bg-emerald-950/60 text-emerald-700 dark:text-emerald-300 text-[10px] font-bold whitespace-nowrap">
              {cameras.length} {t("live.channels_unit", "kênh")}
            </span>
          </div>

          {roleCaps.canManageDevices && (
            <div className="grid grid-cols-2 gap-1.5 mb-2.5">
              <button onClick={onScanLan} className="btn-secondary !px-2 py-1.5 whitespace-nowrap">
                <Search className="w-3.5 h-3.5 shrink-0" />
                {t("live.scan_lan", "Quét LAN")}
              </button>
              <button onClick={onAddCamera} className="btn-primary !px-2 py-1.5 whitespace-nowrap">
                <Plus className="w-3.5 h-3.5 shrink-0" />
                {t("live.add_cam", "Thêm Cam")}
              </button>
            </div>
          )}

          <div className="relative mb-2.5">
            <Search className="w-3.5 h-3.5 text-slate-400 absolute left-3 top-1/2 -translate-y-1/2 pointer-events-none" />
            <input
              value={search}
              onChange={(e) => setSearch(e.target.value)}
              placeholder={t("live.search_cam", "Tìm nhanh camera...")}
              className="input-base pl-9"
            />
          </div>

          <div className="grid grid-cols-4 gap-1 p-1 rounded-xl bg-slate-100 dark:bg-slate-800 mb-3">
            {(
              [
                ["all", "Tất cả"],
                ["online", "Online"],
                ["offline", "Offline"],
                ["rec", "Ghi hình"],
              ] as const
            ).map(([k, lbl]) => (
              <button
                key={k}
                onClick={() => setFilter(k)}
                className={`py-1 rounded-lg text-[10px] font-semibold transition ${
                  filter === k
                    ? "bg-white dark:bg-slate-700 text-slate-900 dark:text-white shadow-sm"
                    : "text-slate-500 dark:text-slate-400"
                }`}
              >
                {lbl}
              </button>
            ))}
          </div>

          <div className="flex-1 overflow-y-auto space-y-1.5 pr-0.5">
            {filteredCameras.length === 0 ? (
              <div className="text-center text-xs text-slate-400 py-10 px-3 leading-relaxed">
                Chưa có thiết bị. Nhấn <strong>Quét LAN</strong> hoặc{" "}
                <strong>Thêm Cam</strong>.
              </div>
            ) : (
              filteredCameras.map((cam) => {
                const channelNo = orderedCameras.findIndex((c) => c.id === cam.id) + 1;
                const isEditing = editingCamId === cam.id;
                return (
                  <div
                    key={cam.id}
                    data-drop-channel={cam.id}
                    onPointerDown={(e) => {
                      if (isEditing || e.button !== 0) return;
                      const target = e.target as HTMLElement | null;
                      if (target?.closest("button, input, select, textarea")) return;
                      startPointerDrag(e, "channel", null, cam);
                    }}
                    onClick={() => {
                      if (Date.now() < suppressClickUntilRef.current) return;
                      if (!isEditing) {
                        handleDropSlotOrCamera(null, cam.id, selectedSlot);
                      }
                    }}
                    className={`p-2 rounded-xl border transition select-none group/item ${
                      pointerDrag?.active &&
                      pointerDrag.hoverChannelId === cam.id &&
                      pointerDrag.camId !== cam.id
                        ? "border-emerald-400 bg-emerald-50/70 dark:bg-emerald-950/40 ring-2 ring-emerald-400/70"
                        : pointerDrag?.active && pointerDrag.kind === "channel" && pointerDrag.camId === cam.id
                        ? "opacity-50 border-blue-400 bg-blue-50/50 dark:bg-blue-950/30"
                        : "bg-slate-50/90 dark:bg-slate-800/70 hover:bg-blue-50/90 dark:hover:bg-slate-800 border-slate-200/70 dark:border-slate-700"
                    } ${isEditing ? "" : "cursor-grab active:cursor-grabbing"}`}
                  >
                    {isEditing ? (
                      <div
                        className="flex items-center gap-1"
                        onClick={(e) => e.stopPropagation()}
                      >
                        <input
                          autoFocus
                          value={editingName}
                          onChange={(e) => setEditingName(e.target.value)}
                          onKeyDown={(e) => {
                            if (e.key === "Enter") void commitInlineRename();
                            if (e.key === "Escape") setEditingCamId(null);
                          }}
                          className="input-base !py-1 !px-2 text-[11px] flex-1 min-w-0"
                          placeholder="Nhập tên camera dễ nhớ..."
                        />
                        <button
                          onClick={() => void commitInlineRename()}
                          title="Lưu tên mới"
                          className="p-1 rounded-lg bg-emerald-600 hover:bg-emerald-500 text-white shrink-0"
                        >
                          <Check className="w-3.5 h-3.5" />
                        </button>
                        <button
                          onClick={() => setEditingCamId(null)}
                          title="Hủy"
                          className="p-1 rounded-lg bg-slate-200 dark:bg-slate-700 text-slate-600 dark:text-slate-200 shrink-0"
                        >
                          <X className="w-3.5 h-3.5" />
                        </button>
                      </div>
                    ) : (
                      <div className="flex items-center justify-between gap-1.5">
                        <div className="min-w-0 flex-1">
                          <div className="flex items-center gap-1.5">
                            <GripVertical className="w-3 h-3 text-slate-400/70 shrink-0" />
                            <span className="px-1 py-0 rounded bg-slate-200/80 dark:bg-slate-700/80 text-[9px] font-bold text-slate-600 dark:text-slate-300 shrink-0">
                              #{channelNo}
                            </span>
                            <span
                              className={`w-1.5 h-1.5 rounded-full shrink-0 ${
                                cam.status === "online" ? "bg-emerald-500" : "bg-slate-400"
                              }`}
                            />
                            <span
                              onDoubleClick={(e) => {
                                e.stopPropagation();
                                startInlineRename(cam);
                              }}
                              title="Nhấn để đưa vào ô đang chọn · Kéo để đổi thứ tự kênh · Nhấp đúp để đổi tên"
                              className="text-[11.5px] font-semibold text-slate-800 dark:text-slate-100 truncate"
                            >
                              {cam.name}
                            </span>
                          </div>
                          <div className="text-[9.5px] text-slate-400 truncate pl-4 mt-0.5">
                            {cam.brand} · {cam.ip}
                          </div>
                        </div>

                        <div
                          className="flex items-center gap-0.5 shrink-0 opacity-75 group-hover/item:opacity-100"
                          onClick={(e) => e.stopPropagation()}
                        >
                          <button
                            onClick={() => handleShiftChannel(cam.id, -1)}
                            disabled={channelNo <= 1}
                            title="Di chuyển kênh lên trên"
                            className="p-1 rounded hover:bg-slate-200 dark:hover:bg-slate-700 text-slate-500 dark:text-slate-300 disabled:opacity-25"
                          >
                            <ArrowUp className="w-3 h-3" />
                          </button>
                          <button
                            onClick={() => handleShiftChannel(cam.id, 1)}
                            disabled={channelNo >= orderedCameras.length}
                            title="Di chuyển kênh xuống dưới"
                            className="p-1 rounded hover:bg-slate-200 dark:hover:bg-slate-700 text-slate-500 dark:text-slate-300 disabled:opacity-25"
                          >
                            <ArrowDown className="w-3 h-3" />
                          </button>
                          <button
                            onClick={() => startInlineRename(cam)}
                            title="Đổi tên camera cho dễ nhớ"
                            className="p-1 rounded hover:bg-blue-100 dark:hover:bg-blue-900/60 text-slate-500 hover:text-blue-600 dark:text-slate-300 dark:hover:text-sky-300"
                          >
                            <Pencil className="w-3 h-3" />
                          </button>
                          {cam.recording_mode !== "off" && (
                            <span className="px-1 py-0.5 rounded bg-rose-500 text-white text-[8.5px] font-bold">
                              REC
                            </span>
                          )}
                        </div>
                      </div>
                    )}
                  </div>
                );
              })
            )}
          </div>
        </div>
      )}

      {/* Center: Multi-View Video Grid */}
      <div className="flex-1 glass-card p-2.5 flex flex-col overflow-hidden min-w-0">
        {/* Toolbar — crisp single/clean flex wrap with nowrap items */}
        <div className="flex flex-wrap items-center justify-between gap-2 pb-2 mb-2 border-b border-slate-200/70 dark:border-slate-800">
          <div className="flex items-center gap-1.5 text-xs shrink-0 whitespace-nowrap">
            <span className="font-bold text-slate-800 dark:text-slate-100 whitespace-nowrap">
              {t("live.page", "Trang")} {page + 1}/{totalPages}
            </span>
            <div className="flex items-center gap-0.5">
              <button
                onClick={() => {
                  setPage((p) => Math.max(0, p - 1));
                  setSlotMap({});
                }}
                className="p-1 rounded-lg hover:bg-slate-100 dark:hover:bg-slate-800 text-slate-500"
              >
                <ChevronLeft className="w-3.5 h-3.5" />
              </button>
              <button
                onClick={() => {
                  setPage((p) => (p + 1) % totalPages);
                  setSlotMap({});
                }}
                className="p-1 rounded-lg hover:bg-slate-100 dark:hover:bg-slate-800 text-slate-500"
              >
                <ChevronRight className="w-3.5 h-3.5" />
              </button>
            </div>
            <div className="flex items-center p-0.5 rounded-xl bg-slate-100 dark:bg-slate-800 border border-slate-200/80 dark:border-slate-700 shrink-0">
              {(
                [
                  ["sd", "SD"],
                  ["hd", "HD"],
                  ["auto", "Tự động"],
                ] as const
              ).map(([q, lbl]) => (
                <button
                  key={q}
                  onClick={() => {
                    setQualityMode(q);
                    onNotify(
                      q === "hd"
                        ? "Đã chuyển toàn bộ luồng xem sang HD (Main Stream)"
                        : q === "sd"
                        ? "Đã chuyển toàn bộ luồng xem sang SD (Sub Stream)"
                        : "Đã bật chế độ HD/SD tự động theo từng camera"
                    );
                  }}
                  className={`px-2 py-1 rounded-lg text-[11px] font-bold whitespace-nowrap transition ${
                    qualityMode === q
                      ? q === "hd"
                        ? "bg-blue-600 text-white shadow-sm"
                        : q === "sd"
                        ? "bg-emerald-600 text-white shadow-sm"
                        : "bg-white dark:bg-slate-700 text-slate-900 dark:text-white shadow-sm"
                      : "text-slate-500 dark:text-slate-400 hover:text-slate-800 dark:hover:text-slate-200"
                  }`}
                >
                  {lbl}
                </button>
              ))}
            </div>
            <span
              className={`hidden 2xl:inline-flex px-2.5 py-1 rounded-full text-[11px] font-semibold whitespace-nowrap ${
                stats?.go2rtc_running
                  ? "bg-emerald-50 dark:bg-emerald-950/60 text-emerald-700 dark:text-emerald-300 border border-emerald-200 dark:border-emerald-800"
                  : "bg-amber-50 dark:bg-amber-950/60 text-amber-700 dark:text-amber-300 border border-amber-200"
              }`}
            >
              go2rtc :{stats?.go2rtc_port ?? 19840}
            </span>
          </div>

          <div className="flex items-center gap-1.5 shrink-0 whitespace-nowrap">
            <select
              value={transport}
              onChange={(e) => setTransport(e.target.value as StreamTransport)}
              className="input-base w-auto py-1 px-2 text-[11px]"
              title="Chọn giao thức truyền hình ảnh"
            >
              <option value="webrtc">Auto (WebRTC)</option>
              <option value="mse">MSE / fMP4</option>
              <option value="mjpeg">MJPEG Stream (Nhẹ)</option>
              <option value="snapshot">Snapshot (2.5s)</option>
            </select>

            <button
              onClick={async () => {
                await api.ensureGo2rtc().catch(() => {});
                onRefresh();
                onNotify("Đã đồng bộ luồng camera với go2rtc");
              }}
              className="btn-secondary !px-2.5 py-1.5 whitespace-nowrap"
              title="Đồng bộ lại luồng camera"
            >
              <RefreshCw className="w-3.5 h-3.5" />
              <span className="hidden xl:inline">Đồng bộ</span>
            </button>
            <button
              onClick={() => {
                api
                  .openSpotMonitorWindow(selectedCamera?.id || null)
                  .then((msg) => onNotify(msg))
                  .catch((e) => onNotify(String(e)));
              }}
              className="btn-secondary !px-2.5 py-1.5 hidden 2xl:inline-flex whitespace-nowrap"
              title="Mở cửa sổ Spot Monitor độc lập kéo sang màn hình phụ thứ 2"
            >
              <Monitor className="w-3.5 h-3.5" />
              Spot Monitor
            </button>
            {settings.hevc_mode === "native_mpv" && (
              <>
                <button
                  onClick={() => {
                    const pageIds = Array.from({ length: cellCount })
                      .map((_, i) => slotMap[i])
                      .filter((id): id is string => Boolean(id));
                    api
                      .openNativeMpvWall(pageIds, qualityMode === "sd" ? "sd" : "hd")
                      .then((msg) => onNotify(msg))
                      .catch((e) => onNotify(String(e)));
                  }}
                  className="btn-primary !px-2.5 py-1.5 whitespace-nowrap !bg-emerald-600 hover:!bg-emerald-500"
                  title="Mở tường video Native GPU (mpv · 0% chuyển mã cho nhiều camera H.265 4K)"
                >
                  <Monitor className="w-3.5 h-3.5" />
                  <span className="hidden xl:inline">Native H.265 Wall</span>
                </button>
                <button
                  onClick={() => {
                    api
                      .closeNativeMpvPlayers()
                      .then((msg) => onNotify(msg))
                      .catch((e) => onNotify(String(e)));
                  }}
                  className="btn-secondary !px-2 py-1.5 whitespace-nowrap text-rose-500"
                  title="Đóng toàn bộ cửa sổ Native GPU (mpv) đang mở"
                >
                  <X className="w-3.5 h-3.5" />
                </button>
              </>
            )}
            {(roleCaps.canPtz || roleCaps.canAi || roleCaps.canPlayback) && (
              <button
                onClick={() => setRightPanelOpen((v) => !v)}
                title={rightPanelOpen ? "Ẩn cột Điều khiển PTZ & AI để phóng rộng video" : "Hiện cột Điều khiển PTZ & AI"}
                className={`btn-secondary !px-2 py-1.5 ${
                  rightPanelOpen ? "border-blue-400 text-blue-600 dark:text-sky-300" : ""
                }`}
              >
                <PanelRight className="w-3.5 h-3.5" />
              </button>
            )}
          </div>
        </div>

        {/* Dynamic Multi-View Grid (strict min-h-0 rows + clean overlay visibility rules) */}
        <div
          className={`flex-1 grid min-h-0 overflow-hidden ${
            cellCount >= 25 ? "gap-1" : cellCount >= 9 ? "gap-1.5" : "gap-2"
          } ${gridClass}`}
        >
          {Array.from({ length: cellCount }).map((_, idx) => {
            const camId = slotMap[idx];
            const cam = cameras.find((c) => c.id === camId) || null;
            const isHeroLayout = layout === "1+5" || layout === "1+7" || layout === "1+12";
            const isHero = isHeroLayout && idx === 0;
            const heroSpanClass = !isHero
              ? ""
              : layout === "1+7"
              ? "col-span-3 row-span-3"
              : "col-span-2 row-span-2";
            // Show floating toolbar & stream stats badge ONLY when <=4 streams, OR on Slot 1 of 1+5 / 1+7 / 1+12
            const showDetailedOverlays = cellCount <= 4 || isHero;

            return (
              <StreamCell
                key={`${layout}-${page}-${idx}`}
                slotIndex={idx}
                camera={cam}
                selected={selectedSlot === idx}
                go2rtcPort={stats?.go2rtc_port ?? 19840}
                go2rtcRunning={stats?.go2rtc_running ?? false}
                transport={resolveCellTransport(isHero)}
                effectiveQuality={resolveCellQuality(cam, isHero)}
                pausedByHidden={pausedByHidden}
                roleCaps={roleCaps}
                settings={settings}
                heroSpanClass={heroSpanClass}
                showDetailedOverlays={showDetailedOverlays}
                cellCount={cellCount}
                isDropTarget={Boolean(
                  pointerDrag?.active &&
                    pointerDrag.hoverSlot === idx &&
                    pointerDrag.fromSlot !== idx
                )}
                isDraggingSource={Boolean(
                  pointerDrag?.active && pointerDrag.fromSlot === idx
                )}
                onStartPointerDrag={(e) => {
                  if (cam) startPointerDrag(e, "slot", idx, cam);
                }}
                onSelect={() => {
                  if (Date.now() < suppressClickUntilRef.current) return;
                  setSelectedSlot(idx);
                }}
                onClearSlot={() =>
                  setSlotMap((prev) => {
                    const n = { ...prev };
                    delete n[idx];
                    return n;
                  })
                }
                onDoubleClick={() => {
                  if (layout !== "1" && cam) {
                    prevLayoutRef.current = layout;
                    setSlotMap({ 0: cam.id });
                    setSelectedSlot(0);
                    onChangeLayout("1");
                  } else {
                    const back = prevLayoutRef.current && prevLayoutRef.current !== "1" ? prevLayoutRef.current : "4";
                    setSlotMap({});
                    onChangeLayout(back);
                  }
                }}
                onSnapshot={handleSnapshot}
                onToggleRecord={handleToggleRecord}
                onToggleCameraQuality={handleToggleCameraQuality}
                onOpenPlayback={onOpenPlayback}
                onQuickPtz={async (targetCam, action, pan = 0, tilt = 0, zoom = 0) => {
                  if (action === "move") {
                    startPtzMoveForCamera(targetCam, pan, tilt, zoom);
                    return;
                  }
                  if (action === "stop") {
                    stopPtzMoveForCamera(targetCam.id);
                    return;
                  }
                  try {
                    const msg = await api.controlPtz({
                      camera_id: targetCam.id,
                      action,
                      pan,
                      tilt,
                      zoom,
                      speed: ptzSpeed / 5,
                    });
                    onNotify(msg);
                  } catch (e) {
                    onNotify(String(e));
                  }
                }}
                onNotify={onNotify}
              />
            );
          })}
        </div>
      </div>

      {/* Right: PTZ, Audio & AI Controls (Sleek compact width & collapsible) */}
      {(roleCaps.canPtz || roleCaps.canAi || roleCaps.canPlayback) && rightPanelOpen && (
      <div className="w-[218px] xl:w-[232px] shrink-0 glass-card p-2.5 flex flex-col overflow-y-auto overflow-x-hidden">
        <div className="flex items-center justify-between gap-1.5 mb-2.5">
          <h3 className="text-[11.5px] font-bold text-slate-800 dark:text-slate-100 truncate">
            {roleCaps.canAi
              ? t("live.controls_ai", "Điều khiển & AI")
              : t("live.ptz_playback", "PTZ & Xem lại")}
          </h3>
          <div className="flex items-center gap-1 min-w-0 shrink-0">
            <span className="px-2 py-0.5 rounded-full bg-blue-50 dark:bg-blue-950/60 text-blue-600 dark:text-blue-300 text-[9.5px] font-semibold truncate max-w-[84px]">
              {selectedCamera ? selectedCamera.name : t("live.none_selected", "Chưa chọn")}
            </span>
            {selectedCamera && (
              <button
                onClick={() => startInlineRename(selectedCamera)}
                title="Đổi tên camera đang chọn"
                className="p-1 rounded-md hover:bg-slate-200 dark:hover:bg-slate-700 text-slate-400 hover:text-blue-600 dark:hover:text-sky-300 shrink-0"
              >
                <Pencil className="w-3 h-3" />
              </button>
            )}
          </div>
        </div>

        <div
          className={`grid gap-1 p-0.5 rounded-xl bg-slate-100 dark:bg-slate-800 mb-3 ${
            roleCaps.canAi ? "grid-cols-3" : "grid-cols-2"
          }`}
        >
          {(
            [
              ["ptz", "PTZ", roleCaps.canPtz],
              ["ai", "AI", roleCaps.canAi],
              ["playback", "Xem lại", roleCaps.canPlayback],
            ] as const
          )
            .filter(([, , allowed]) => allowed)
            .map(([k, lbl]) => (
              <button
                key={k}
                onClick={() => setRightTab(k)}
                className={`py-1 rounded-lg text-[10.5px] font-semibold transition ${
                  rightTab === k
                    ? "bg-white dark:bg-slate-700 text-blue-600 dark:text-blue-300 shadow-sm"
                    : "text-slate-500 dark:text-slate-400"
                }`}
              >
                {lbl}
              </button>
            ))}
        </div>

        {rightTab === "ptz" && (
          <div className="space-y-3">
            <div className="flex items-center justify-between text-[11px]">
              <span className="font-bold text-slate-700 dark:text-slate-200">
                PTZ 8 hướng
              </span>
              <span className="text-[9.5px] text-slate-400">ONVIF SOAP</span>
            </div>

            {/* Compact 8-Way Compass */}
            <div className="flex justify-center">
              <div className="w-36 h-36 rounded-full bg-slate-50 dark:bg-slate-800/80 border border-slate-200 dark:border-slate-700 shadow-inner grid grid-cols-3 grid-rows-3 place-items-center p-1.5">
                {[
                  { lbl: "↖", p: -1, t: 1 },
                  { lbl: "↑", p: 0, t: 1 },
                  { lbl: "↗", p: 1, t: 1 },
                  { lbl: "←", p: -1, t: 0 },
                  { lbl: "STOP", p: 0, t: 0 },
                  { lbl: "→", p: 1, t: 0 },
                  { lbl: "↙", p: -1, t: -1 },
                  { lbl: "↓", p: 0, t: -1 },
                  { lbl: "↘", p: 1, t: -1 },
                ].map((btn) =>
                  btn.lbl === "STOP" ? (
                    <button
                      key="stop"
                      onClick={() => sendPtz("stop")}
                      title="Dừng PTZ"
                      className="w-9 h-9 rounded-full bg-blue-600 hover:bg-blue-700 text-white shadow-md flex items-center justify-center"
                    >
                      <Square className="w-3 h-3" />
                    </button>
                  ) : (
                    <button
                      key={btn.lbl}
                      onPointerDown={() => startPtzMove(btn.p, btn.t, 0)}
                      onPointerUp={stopPtzMove}
                      onPointerLeave={stopPtzMove}
                      onPointerCancel={stopPtzMove}
                      className="w-8 h-8 rounded-full bg-white dark:bg-slate-700 hover:bg-blue-50 dark:hover:bg-slate-600 active:bg-blue-600 active:text-white text-slate-700 dark:text-slate-100 border border-slate-200/80 dark:border-slate-600 text-[11px] font-bold shadow-sm transition"
                    >
                      {btn.lbl}
                    </button>
                  )
                )}
              </div>
            </div>

            {/* Optical Zoom */}
            <div className="space-y-1">
              <div className="flex justify-between text-[10.5px] font-semibold text-slate-600 dark:text-slate-300">
                <span>Zoom quang học</span>
                <span>{zoomVal}%</span>
              </div>
              <div className="flex items-center gap-1.5">
                <button
                  onClick={() => {
                    setZoomVal((z) => Math.max(0, z - 10));
                    sendPtz("move", 0, 0, -0.6);
                  }}
                  className="btn-secondary !px-2 !py-0.5 shrink-0"
                >
                  -
                </button>
                <input
                  type="range"
                  min={0}
                  max={100}
                  value={zoomVal}
                  onChange={(e) => setZoomVal(Number(e.target.value))}
                  className="min-w-0 flex-1 accent-blue-600"
                />
                <button
                  onClick={() => {
                    setZoomVal((z) => Math.min(100, z + 10));
                    sendPtz("move", 0, 0, 0.6);
                  }}
                  className="btn-secondary !px-2 !py-0.5 shrink-0"
                >
                  +
                </button>
              </div>
            </div>

            {/* Speed & Home */}
            <div className="space-y-1">
              <div className="flex justify-between text-[10.5px] font-semibold text-slate-600 dark:text-slate-300">
                <span>Tốc độ ({ptzSpeed})</span>
                <span>F{ptzSpeed}</span>
              </div>
              <div className="flex items-center gap-1.5">
                <button
                  onClick={() => sendPtz("home")}
                  className="btn-secondary !px-2 !py-1 shrink-0 text-[11px]"
                >
                  <Home className="w-3 h-3" />
                  Home
                </button>
                <input
                  type="range"
                  min={1}
                  max={5}
                  value={ptzSpeed}
                  onChange={(e) => setPtzSpeed(Number(e.target.value))}
                  className="min-w-0 flex-1 accent-blue-600"
                />
              </div>
            </div>

            {/* Presets P1..P8 */}
            <div className="pt-2 border-t border-slate-200/70 dark:border-slate-800 space-y-1.5">
              <div className="flex justify-between items-center text-[10.5px]">
                <span className="font-bold text-slate-700 dark:text-slate-200">
                  Preset (P1–P8)
                </span>
                <span className="text-slate-400">Gọi nhanh</span>
              </div>
              <div className="grid grid-cols-4 gap-1">
                {["1", "2", "3", "4", "5", "6", "7", "8"].map((p) => (
                  <button
                    key={p}
                    onClick={() => {
                      setSelectedPreset(p);
                      sendPtz("goto_preset", 0, 0, 0, p);
                    }}
                    className={`py-1 rounded-lg text-[10.5px] font-semibold border transition ${
                      selectedPreset === p
                        ? "bg-blue-50 dark:bg-blue-950/60 border-blue-400 text-blue-700 dark:text-blue-300"
                        : "bg-white dark:bg-slate-800 border-slate-200 dark:border-slate-700 text-slate-600 dark:text-slate-300 hover:border-blue-300"
                    }`}
                  >
                    P{p}
                  </button>
                ))}
              </div>
              <div className="flex items-center gap-1">
                <select
                  value={selectedPreset}
                  onChange={(e) => setSelectedPreset(e.target.value)}
                  className="input-base min-w-0 flex-1 !px-2 !py-1 text-[11px]"
                >
                  {[1, 2, 3, 4, 5, 6, 7, 8].map((n) => (
                    <option key={n} value={String(n)}>
                      Preset {n}
                    </option>
                  ))}
                </select>
                <button
                  onClick={() => sendPtz("goto_preset", 0, 0, 0, selectedPreset)}
                  className="btn-secondary !px-2 !py-1 text-[11px] shrink-0"
                >
                  Gọi
                </button>
                <button
                  onClick={() => sendPtz("set_preset", 0, 0, 0, selectedPreset)}
                  className="btn-primary !px-2 !py-1 text-[11px] shrink-0"
                >
                  Lưu
                </button>
              </div>
            </div>

            {/* Auto-Patrol — clean flex with min-w-0 so Lưu button NEVER clips */}
            <div className="pt-2 border-t border-slate-200/70 dark:border-slate-800 space-y-1.5">
              <label className="flex items-center gap-1.5 text-[11px] font-medium text-slate-700 dark:text-slate-200 cursor-pointer">
                <input
                  type="checkbox"
                  checked={patrolEnabled}
                  onChange={(e) => setPatrolEnabled(e.target.checked)}
                  className="rounded accent-blue-600 shrink-0"
                />
                <span className="truncate">Tuần tra PTZ (Auto-Patrol)</span>
              </label>
              <div className="flex items-center gap-1">
                <input
                  value={patrolPresets}
                  onChange={(e) => setPatrolPresets(e.target.value)}
                  placeholder="1,2,3"
                  className="input-base min-w-0 flex-1 !px-2 !py-1 text-[11px]"
                />
                <input
                  type="number"
                  value={patrolSec}
                  onChange={(e) => setPatrolSec(Number(e.target.value) || 8)}
                  className="input-base w-10 shrink-0 !px-1 !py-1 text-center text-[11px] no-spinner"
                  title="Số giây dừng mỗi điểm"
                />
                <button
                  onClick={() =>
                    onNotify(`Đã lưu lịch tuần tra Preset [${patrolPresets}] mỗi ${patrolSec}s`)
                  }
                  className="btn-primary !px-2 !py-1 text-[11px] shrink-0"
                >
                  Lưu
                </button>
              </div>
            </div>
          </div>
        )}

        {rightTab === "ai" && (
          <div className="space-y-3">
            <button
              onClick={handleAnalyzeGemini}
              disabled={!selectedCamera}
              className="btn-primary w-full py-2.5"
            >
              <Sparkles className="w-3.5 h-3.5" />
              Phân tích khung hình bằng Gemini AI
            </button>
            <div className="space-y-2">
              {recentEvents.length === 0 ? (
                <div className="text-xs text-slate-400 text-center py-8">
                  Chưa có sự kiện AI cho camera này.
                </div>
              ) : (
                recentEvents.slice(0, 8).map((ev) => (
                  <div
                    key={ev.id}
                    className="p-2.5 rounded-xl bg-slate-50 dark:bg-slate-800/80 border border-slate-200/80 dark:border-slate-700 text-xs space-y-1"
                  >
                    <div className="flex justify-between font-semibold text-slate-800 dark:text-slate-100">
                      <span>{ev.summary}</span>
                      <span className="text-[10px] text-blue-600">
                        {Math.round(ev.confidence * 100)}%
                      </span>
                    </div>
                    {ev.gemini_analysis && (
                      <p className="text-[11px] text-slate-600 dark:text-slate-300 leading-relaxed">
                        {ev.gemini_analysis}
                      </p>
                    )}
                    <div className="text-[10px] text-slate-400">{ev.created_at}</div>
                  </div>
                ))
              )}
            </div>
          </div>
        )}

        {rightTab === "playback" && (
          <div className="text-xs text-slate-500 dark:text-slate-400 space-y-3 py-4 text-center">
            <Maximize2 className="w-6 h-6 mx-auto opacity-50" />
            <p>
              Xem lại video lưu trên <strong>thẻ nhớ MicroSD camera</strong> hoặc ổ cứng máy tính, Timeline 24h và xuất clip MP4 kèm mã SHA-256.
            </p>
            <button
              onClick={() => {
                const target = selectedCamera || cameras[0];
                if (target) onOpenPlayback?.(target);
              }}
              disabled={!selectedCamera && cameras.length === 0}
              className="btn-primary w-full py-2.5"
            >
              Mở Xem lại {selectedCamera ? `· ${selectedCamera.name}` : "Thẻ nhớ / Ghi hình"}
            </button>
          </div>
        )}
      </div>
      )}

      {/* Floating Pointer Drag Ghost Pill (works 100% reliably in Tauri WebView2) */}
      {pointerDrag?.active && (
        <div
          style={{ left: pointerDrag.x + 14, top: pointerDrag.y + 14 }}
          className="fixed pointer-events-none z-[9999] px-3 py-1.5 rounded-xl bg-blue-600/95 text-white text-xs font-bold shadow-2xl border border-sky-300/60 backdrop-blur-md flex items-center gap-2 whitespace-nowrap"
        >
          <GripVertical className="w-3.5 h-3.5 opacity-80" />
          <span>{pointerDrag.label}</span>
          {pointerDrag.hoverSlot !== null ? (
            <span className="px-1.5 py-0.5 rounded bg-emerald-500 text-[10px]">
              → Ô {pointerDrag.hoverSlot + 1}
            </span>
          ) : pointerDrag.hoverChannelId && pointerDrag.hoverChannelId !== pointerDrag.camId ? (
            <span className="px-1.5 py-0.5 rounded bg-emerald-500 text-[10px]">
              → Đổi thứ tự kênh
            </span>
          ) : null}
        </div>
      )}
    </div>
  );
};
