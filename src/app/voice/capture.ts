// I campioni del microfono per la conversazione a voce, con Web Audio. Non si conservano.

import workletUrl from "./capture.worklet.js?url&no-inline";
import { VOICE_SAMPLE_RATE } from "../../lib/voice/pcm";

/** Passa a `onAudio` i campioni di `stream` (16 bit, 16 kHz) finché non si chiama la funzione restituita. */
export async function captureVoice(stream: MediaStream, onAudio: (samples: Int16Array) => void): Promise<() => void> {
  const context = new AudioContext({ sampleRate: VOICE_SAMPLE_RATE, latencyHint: "interactive" });
  const stop = () => {
    if (context.state !== "closed") void context.close();
  };
  try {
    await context.audioWorklet.addModule(workletUrl);
    const source = context.createMediaStreamSource(stream);
    const node = new AudioWorkletNode(context, "voice-capture", { numberOfOutputs: 0, channelCount: 1 });
    node.port.onmessage = (e: MessageEvent<Int16Array>) => onAudio(e.data);
    source.connect(node);
    await context.resume();
  } catch (e) {
    stop();
    throw e;
  }
  return stop;
}
