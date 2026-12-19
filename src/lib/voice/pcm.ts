// Conti sui campioni audio della conversazione a voce. Puro.

/** Frequenza a cui ascolta il motore. */
export const VOICE_SAMPLE_RATE = 16_000;
/** Volume, in decibel sotto il fondo scala, da cui l'indicatore comincia a muoversi e a cui è pieno. */
const LEVEL_FLOOR_DB = -55;
const LEVEL_FULL_DB = -15;
/** Sotto questa ampiezza, all'inizio di una frase letta, non si sente nulla. */
const AUDIBLE = 0.004;
/** Silenzio lasciato prima del primo suono, per non tagliarne l'attacco. */
const LEAD_SECONDS = 0.01;

/** Da 0 (silenzio) a 1 (voce forte): quanto riceve il microfono. */
export function levelOf(samples: Int16Array): number {
  if (samples.length === 0) return 0;
  let energy = 0;
  for (const sample of samples) energy += (sample / 32_768) ** 2;
  const db = 10 * Math.log10(energy / samples.length + 1e-12);
  return Math.max(0, Math.min(1, (db - LEVEL_FLOOR_DB) / (LEVEL_FULL_DB - LEVEL_FLOOR_DB)));
}

/** Da che secondo far partire una frase: la voce di Windows comincia con un decimo di secondo di silenzio. */
export function soundStart(samples: Float32Array, sampleRate: number): number {
  const first = samples.findIndex((sample) => Math.abs(sample) >= AUDIBLE);
  return first < 0 ? 0 : Math.max(0, first / sampleRate - LEAD_SECONDS);
}
