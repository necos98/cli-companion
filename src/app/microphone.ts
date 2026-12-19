// Il microfono dell'app, collegato al browser: un'istanza sola, condivisa dai
// suoni di notifica, dalla dettatura e dalla conversazione a voce (regole in
// `lib/microphone.ts`).

import { report } from "../lib/errors";
import { createMicrophone } from "../lib/microphone";
import { captureVoice } from "./voice/capture";

export const microphone = createMicrophone({
  supported: () =>
    typeof navigator !== "undefined" && !!navigator.mediaDevices?.getUserMedia && typeof MediaRecorder !== "undefined",
  open: () => navigator.mediaDevices.getUserMedia({ audio: true }),
  recorder: (stream) => new MediaRecorder(stream),
  openForListening: () =>
    navigator.mediaDevices.getUserMedia({
      audio: { echoCancellation: true, noiseSuppression: true, autoGainControl: true, channelCount: 1 },
    }),
  capture: captureVoice,
  onPageHide: (listener) => {
    window.addEventListener("pagehide", listener);
    return () => window.removeEventListener("pagehide", listener);
  },
  onError: report,
});
