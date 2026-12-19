// Le casse della conversazione a voce: suona le frasi preparate dal backend, si ferma a comando. Passa dal browser perché
// è lui a togliere dal microfono ciò che sta suonando.

import { monoSamples } from "../../lib/audioDecode";
import { soundStart } from "../../lib/voice/pcm";
import type { Clip } from "../../lib/voice/speechQueue";

/** Il suono di fine turno: breve e basso, si sente senza disturbare. */
const TONE_HZ = 660;
const TONE_SECONDS = 0.07;
const TONE_GAIN = 0.05;

export function createPlayer() {
  const context = new AudioContext({ latencyHint: "interactive" });
  let current: AudioBufferSourceNode | null = null;

  return {
    async clip(wav: ArrayBuffer): Promise<Clip> {
      const buffer = await context.decodeAudioData(wav);
      const from = soundStart(monoSamples(buffer), buffer.sampleRate);
      return {
        play: (onSound) =>
          new Promise((resolve) => {
            const source = context.createBufferSource();
            source.buffer = buffer;
            source.connect(context.destination);
            source.onended = () => {
              if (current === source) current = null;
              resolve();
            };
            current = source;
            source.start(0, from);
            onSound();
          }),
      };
    },
    tone(): void {
      const oscillator = context.createOscillator();
      const gain = context.createGain();
      const end = context.currentTime + TONE_SECONDS;
      oscillator.frequency.value = TONE_HZ;
      gain.gain.setValueAtTime(TONE_GAIN, context.currentTime);
      gain.gain.exponentialRampToValueAtTime(TONE_GAIN / 100, end);
      oscillator.connect(gain).connect(context.destination);
      oscillator.start();
      oscillator.stop(end);
    },
    pause: (): void => void context.suspend(),
    resume: (): void => void context.resume(),
    silence(): void {
      current?.stop();
      current = null;
    },
    /** Quanto passa fra il suono preparato e quello che esce dalle casse. */
    latencyMs: (): number => (context.baseLatency + context.outputLatency) * 1000,
    close: (): void => void context.close(),
  };
}

export type Player = ReturnType<typeof createPlayer>;
