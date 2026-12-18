// Decodifica con Web Audio di un suono caricato o di una registrazione. Un
// contesto offline non apre il dispositivo d'uscita (nessun vincolo di autoplay).

import { downmix } from "./soundClip.ts";

/**
 * Decodifica un audio e lo ricampiona a `sampleRate`. `decodeAudioData` stacca il
 * buffer che riceve: chi chiama passa una copia se gli serve ancora.
 */
export function decodeAudio(bytes: ArrayBuffer, sampleRate: number): Promise<AudioBuffer> {
  return new OfflineAudioContext(1, 1, sampleRate).decodeAudioData(bytes);
}

/** I campioni di un audio decodificato, in un canale solo. */
export function monoSamples(buffer: AudioBuffer): Float32Array {
  return downmix(Array.from({ length: buffer.numberOfChannels }, (_, i) => buffer.getChannelData(i)));
}
