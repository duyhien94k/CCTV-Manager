import { api } from "../api";
import type { AlertConfig, SecurityEvent } from "../types";

let activeAudioCtx: AudioContext | null = null;
let sirenStopTimer: number | null = null;
let cameraAlarmPc: RTCPeerConnection | null = null;

/** Stops any active PC siren, Vietnamese TTS speech, or camera speaker tone immediately. */
export function stopLocalAlarm() {
  if (sirenStopTimer !== null) {
    window.clearTimeout(sirenStopTimer);
    sirenStopTimer = null;
  }
  if (activeAudioCtx) {
    try {
      activeAudioCtx.close();
    } catch {}
    activeAudioCtx = null;
  }
  if (cameraAlarmPc) {
    try {
      cameraAlarmPc.close();
    } catch {}
    cameraAlarmPc = null;
  }
  if (typeof window !== "undefined" && "speechSynthesis" in window) {
    try {
      window.speechSynthesis.cancel();
    } catch {}
  }
}

/** Synthesizes a piercing dual-tone security siren using Web Audio API (no external wav needed). */
export function playPcSiren(durationMs = 5500) {
  stopLocalAlarm();
  try {
    const AudioCtx = window.AudioContext || (window as unknown as { webkitAudioContext: typeof AudioContext }).webkitAudioContext;
    const ctx = new AudioCtx();
    activeAudioCtx = ctx;

    const osc = ctx.createOscillator();
    const lfo = ctx.createOscillator();
    const lfoGain = ctx.createGain();
    const masterGain = ctx.createGain();

    osc.type = "sawtooth";
    osc.frequency.value = 920;

    lfo.type = "sine";
    lfo.frequency.value = 2.4;
    lfoGain.gain.value = 340;

    masterGain.gain.value = 0.22;

    lfo.connect(lfoGain);
    lfoGain.connect(osc.frequency);
    osc.connect(masterGain);
    masterGain.connect(ctx.destination);

    osc.start();
    lfo.start();

    sirenStopTimer = window.setTimeout(() => {
      if (activeAudioCtx === ctx) {
        try {
          osc.stop();
          lfo.stop();
          ctx.close();
        } catch {}
        activeAudioCtx = null;
      }
    }, durationMs);
  } catch {}
}

/** Speaks a Vietnamese security alert over PC speakers using Web Speech API (TTS). */
export function speakVietnameseAlert(text: string) {
  if (typeof window === "undefined" || !("speechSynthesis" in window)) return;
  try {
    window.speechSynthesis.cancel();
    const utter = new SpeechSynthesisUtterance(text);
    utter.lang = "vi-VN";
    utter.rate = 1.05;
    utter.pitch = 1.0;
    utter.volume = 1.0;
    const voices = window.speechSynthesis.getVoices();
    const viVoice = voices.find((v) => v.lang.toLowerCase().startsWith("vi"));
    if (viVoice) utter.voice = viVoice;
    window.speechSynthesis.speak(utter);
  } catch {}
}

/** Pushes a synthesized deterrence alarm tone directly to the camera speaker via go2rtc WebRTC backchannel. */
export async function playCameraSpeakerAlarm(
  go2rtcPort: number,
  cameraId: string,
  durationMs = 4500
): Promise<boolean> {
  try {
    const AudioCtx = window.AudioContext || (window as unknown as { webkitAudioContext: typeof AudioContext }).webkitAudioContext;
    const ctx = new AudioCtx();
    const dest = ctx.createMediaStreamDestination();
    const osc = ctx.createOscillator();
    const lfo = ctx.createOscillator();
    const lfoGain = ctx.createGain();
    const gain = ctx.createGain();

    osc.type = "square";
    osc.frequency.value = 1000;
    lfo.frequency.value = 3.0;
    lfoGain.gain.value = 300;
    gain.gain.value = 0.35;

    lfo.connect(lfoGain);
    lfoGain.connect(osc.frequency);
    osc.connect(gain);
    gain.connect(dest);
    osc.start();
    lfo.start();

    const pc = new RTCPeerConnection({ iceServers: [] });
    dest.stream.getAudioTracks().forEach((t) => pc.addTrack(t, dest.stream));
    const offer = await pc.createOffer();
    await pc.setLocalDescription(offer);

    const res = await fetch(
      `http://127.0.0.1:${go2rtcPort}/api/webrtc?src=${encodeURIComponent(`${cameraId}_sub`)}`,
      {
        method: "POST",
        headers: { "Content-Type": "application/sdp" },
        body: offer.sdp,
      }
    );
    if (!res.ok) {
      pc.close();
      ctx.close();
      return false;
    }
    const answerSdp = await res.text();
    await pc.setRemoteDescription({ type: "answer", sdp: answerSdp });
    cameraAlarmPc = pc;

    window.setTimeout(() => {
      try {
        osc.stop();
        lfo.stop();
        pc.close();
        ctx.close();
      } catch {}
      if (cameraAlarmPc === pc) cameraAlarmPc = null;
    }, durationMs);
    return true;
  } catch {
    return false;
  }
}

/** Triggers all enabled LocalAlarm active deterrence actions for a security event. */
export async function triggerLocalAlarm(
  ev: SecurityEvent,
  cfg: AlertConfig,
  go2rtcPort?: number
) {
  if (!cfg.local_alarm_enabled) return;

  if (cfg.local_alarm_siren !== false) {
    playPcSiren(5000);
  }
  if (cfg.local_alarm_tts !== false) {
    const baseMsg =
      cfg.local_alarm_message?.trim() ||
      "Cảnh báo an ninh! Phát hiện xâm nhập trái phép.";
    speakVietnameseAlert(`${baseMsg} Tại camera ${ev.camera_name}.`);
  }
  if (cfg.local_alarm_spot_monitor) {
    api.openSpotMonitorWindow(ev.camera_id).catch(() => {});
  }
  if (cfg.local_alarm_camera_speaker && go2rtcPort && ev.camera_id) {
    playCameraSpeakerAlarm(go2rtcPort, ev.camera_id, 4500).catch(() => {});
  }
}
