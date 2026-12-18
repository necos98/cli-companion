// Il microfono dell'app, collegato al browser: un'istanza sola, condivisa dai
// suoni di notifica e dalla dettatura (regole in `lib/microphone.ts`).

import { report } from "../lib/errors";
import { createMicrophone } from "../lib/microphone";

export const microphone = createMicrophone({
  supported: () =>
    typeof navigator !== "undefined" && !!navigator.mediaDevices?.getUserMedia && typeof MediaRecorder !== "undefined",
  open: () => navigator.mediaDevices.getUserMedia({ audio: true }),
  recorder: (stream) => new MediaRecorder(stream),
  onPageHide: (listener) => {
    window.addEventListener("pagehide", listener);
    return () => window.removeEventListener("pagehide", listener);
  },
  onError: report,
});
