// Gira nel thread audio del browser: raccoglie i campioni del microfono e li manda a pezzi, a 16 bit.
/* global AudioWorkletProcessor, registerProcessor */

/** Campioni di un pezzo: 32 ms a 16 kHz, quanto un blocco del motore di ascolto. */
const CHUNK = 512;
const FULL_SCALE = 32767;

class VoiceCapture extends AudioWorkletProcessor {
  constructor() {
    super();
    this.chunk = new Int16Array(CHUNK);
    this.filled = 0;
  }

  process([input]) {
    const samples = input?.[0];
    if (!samples) return true;
    for (const sample of samples) {
      this.chunk[this.filled++] = Math.round(Math.max(-1, Math.min(1, sample)) * FULL_SCALE);
      if (this.filled === CHUNK) {
        this.port.postMessage(this.chunk, [this.chunk.buffer]);
        this.chunk = new Int16Array(CHUNK);
        this.filled = 0;
      }
    }
    return true;
  }
}

registerProcessor("voice-capture", VoiceCapture);
