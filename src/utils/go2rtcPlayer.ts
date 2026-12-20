/**
 * Shared go2rtc WebRTC + WebSocket-MSE (H.264-safe) helpers for WebView2 / Desktop.
 *
 * Why this exists:
 * - Modern Edge/WebView2 (Chromium 136+) advertises H.265/HEVC in WebRTC SDP offers
 *   and accepts HEVC in plain `/api/stream.mp4`, even on Windows machines without
 *   the paid Microsoft HEVC Video Extension — causing black screens (`videoWidth === 0`).
 * - Calling `setCodecPreferences` to advertise H.264 only forces go2rtc v1.11+ to
 *   pass-through H.264 cameras at 0% CPU and hardware-transcode H.265 cameras to H.264.
 * - Using go2rtc's native WebSocket MSE (`/api/ws`) with an explicit `avc1` + `mp4a`
 *   codec list guarantees H.264 + AAC fMP4 playback in WebView2 without raw HEVC.
 */

export function setupH264WebRtcTransceivers(pc: RTCPeerConnection): void {
  const videoTransceiver = pc.addTransceiver("video", { direction: "recvonly" });
  try {
    if (
      typeof videoTransceiver.setCodecPreferences === "function" &&
      typeof RTCRtpReceiver !== "undefined" &&
      typeof RTCRtpReceiver.getCapabilities === "function"
    ) {
      const caps = RTCRtpReceiver.getCapabilities("video");
      if (caps && Array.isArray(caps.codecs) && caps.codecs.length > 0) {
        // Prefer H.264 only (no H265/HEVC) so go2rtc never passes raw HEVC into WebView2.
        const h264Only = caps.codecs.filter(
          (c) => c.mimeType.toLowerCase() === "video/h264"
        );
        if (h264Only.length > 0) {
          videoTransceiver.setCodecPreferences(h264Only);
        } else {
          // Fallback: exclude H.265/HEVC while keeping VP8/VP9 if H.264 unavailable
          const noHevc = caps.codecs.filter((c) => {
            const m = c.mimeType.toLowerCase();
            return m !== "video/h265" && m !== "video/hevc";
          });
          if (noHevc.length > 0) {
            videoTransceiver.setCodecPreferences(noHevc);
          }
        }
      }
    }
  } catch {
    // Ignore if runtime restricts setCodecPreferences
  }
  pc.addTransceiver("audio", { direction: "recvonly" });
}

export interface WsMseCallbacks {
  onLive?: () => void;
  onError?: () => void;
}

const MSE_H264_CODECS = "avc1.640029,avc1.4D401F,avc1.42E01E,mp4a.40.2";

export function startGo2RtcWsMse(
  video: HTMLVideoElement,
  go2rtcPort: number,
  streamKey: string,
  callbacks: WsMseCallbacks = {}
): () => void {
  let closed = false;
  let ws: WebSocket | null = null;
  let ms: MediaSource | null = null;
  let sb: SourceBuffer | null = null;
  let objectUrl: string | null = null;
  let trimTimer: ReturnType<typeof setInterval> | null = null;
  const queue: Uint8Array[] = [];
  let pendingMime: string | null = null;
  let notifiedLive = false;

  const cleanup = () => {
    if (closed) return;
    closed = true;
    if (trimTimer) {
      clearInterval(trimTimer);
      trimTimer = null;
    }
    queue.length = 0;
    if (ws) {
      try {
        ws.onopen = null;
        ws.onmessage = null;
        ws.onerror = null;
        ws.onclose = null;
        ws.close();
      } catch {}
      ws = null;
    }
    if (ms) {
      try {
        if (ms.readyState === "open") {
          ms.endOfStream();
        }
      } catch {}
      ms = null;
    }
    sb = null;
    if (objectUrl) {
      try {
        URL.revokeObjectURL(objectUrl);
      } catch {}
      objectUrl = null;
    }
    try {
      video.pause();
      video.srcObject = null;
      video.removeAttribute("src");
      video.load();
    } catch {}
  };

  // Fallback if MediaSource API is unavailable
  if (typeof MediaSource === "undefined") {
    video.srcObject = null;
    video.src = `http://127.0.0.1:${go2rtcPort}/api/stream.mp4?src=${encodeURIComponent(
      `ffmpeg:${streamKey}#video=h264#hardware`
    )}&t=${Date.now()}`;
    video.play().catch(() => {});
    return cleanup;
  }

  const flushQueue = () => {
    if (closed || !sb || sb.updating || queue.length === 0) return;
    if (!ms || ms.readyState !== "open") return;
    const chunk = queue.shift();
    if (!chunk) return;
    try {
      sb.appendBuffer(chunk as BufferSource);
    } catch (err) {
      // Recover from QuotaExceededError by trimming old buffer
      if (
        err instanceof DOMException &&
        err.name === "QuotaExceededError" &&
        sb.buffered.length > 0
      ) {
        try {
          const end = sb.buffered.end(sb.buffered.length - 1);
          const trimTo = Math.max(0, end - 2.0);
          if (trimTo > sb.buffered.start(0) + 0.5) {
            queue.unshift(chunk);
            sb.remove(0, trimTo);
            return;
          }
        } catch {}
      }
      callbacks.onError?.();
    }
  };

  const attachSourceBuffer = (mime: string) => {
    if (closed || !ms || ms.readyState !== "open" || sb) return;
    try {
      if (!MediaSource.isTypeSupported(mime)) {
        // Retry with video-only avc1 MIME if audio codec unsupported
        const videoOnly = mime.replace(/,?\s*mp4a[^"]*/i, "");
        if (MediaSource.isTypeSupported(videoOnly)) {
          mime = videoOnly;
        }
      }
      sb = ms.addSourceBuffer(mime);
      sb.mode = "segments";
      sb.addEventListener("updateend", () => {
        if (closed || !sb) return;
        if (!notifiedLive && sb.buffered.length > 0) {
          notifiedLive = true;
          callbacks.onLive?.();
          video.play().catch(() => {});
        }
        flushQueue();
      });
      flushQueue();
    } catch {
      callbacks.onError?.();
    }
  };

  ms = new MediaSource();
  objectUrl = URL.createObjectURL(ms);
  video.srcObject = null;
  video.src = objectUrl;

  ms.addEventListener("sourceopen", () => {
    if (closed) return;
    if (pendingMime) {
      const m = pendingMime;
      pendingMime = null;
      attachSourceBuffer(m);
    }
  });

  // Periodic buffer trim & live-edge catch-up for stable 24/7 RAM usage
  trimTimer = setInterval(() => {
    if (closed || !sb || sb.updating || sb.buffered.length === 0) return;
    try {
      const start = sb.buffered.start(0);
      const end = sb.buffered.end(sb.buffered.length - 1);
      // Keep live latency tight (< 3.5s)
      if (!video.paused && end - video.currentTime > 3.5) {
        video.currentTime = Math.max(start, end - 0.35);
      }
      // Trim anything older than 8 seconds behind live edge
      const safeRemoveEnd = Math.min(video.currentTime - 2.0, end - 8.0);
      if (safeRemoveEnd > start + 2.0) {
        sb.remove(start, safeRemoveEnd);
      }
    } catch {}
  }, 6000);

  ws = new WebSocket(
    `ws://127.0.0.1:${go2rtcPort}/api/ws?src=${encodeURIComponent(streamKey)}`
  );
  ws.binaryType = "arraybuffer";

  ws.onopen = () => {
    if (closed || !ws) return;
    ws.send(JSON.stringify({ type: "mse", value: MSE_H264_CODECS }));
  };

  ws.onmessage = (ev) => {
    if (closed) return;
    if (typeof ev.data === "string") {
      try {
        const msg = JSON.parse(ev.data);
        if (msg.type === "mse" && typeof msg.value === "string") {
          if (ms && ms.readyState === "open") {
            attachSourceBuffer(msg.value);
          } else {
            pendingMime = msg.value;
          }
        } else if (msg.type === "error") {
          callbacks.onError?.();
        }
      } catch {}
      return;
    }
    if (ev.data instanceof ArrayBuffer) {
      // Cap queue size so slow tabs never accumulate unbounded RAM
      if (queue.length > 64) {
        queue.splice(0, queue.length - 16);
      }
      queue.push(new Uint8Array(ev.data));
      flushQueue();
    }
  };

  ws.onerror = () => {
    if (!closed) callbacks.onError?.();
  };

  ws.onclose = () => {
    if (!closed) callbacks.onError?.();
  };

  return cleanup;
}
