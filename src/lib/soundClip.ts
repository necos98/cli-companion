// Suoni di notifica personalizzati: regole e codifica, senza I/O. Un suono
// caricato o registrato si decodifica (in `app/actions/notifySounds.ts`), si
// controlla la durata e si salva come WAV PCM 16 bit mono a frequenza fissa.
// Il backend ricontrolla tutto (`src-tauri/src/notify_sounds/wav.rs`).

/** Durata massima di un suono personalizzato. */
export const MAX_SOUND_SECONDS = 8;
/** Frequenza del WAV salvato: la decodifica ricampiona a questa. */
export const SOUND_SAMPLE_RATE = 44_100;
/** File più grandi non si provano nemmeno a decodificare (8 s in qualunque formato sensato stanno sotto). */
export const MAX_INPUT_FILE_BYTES = 20 * 1024 * 1024;
/** Estensioni e tipi proposti dal selettore dei file (WebView2 li decodifica). */
export const SOUND_FILE_ACCEPT = "audio/*,.wav,.mp3,.ogg,.oga,.m4a,.aac,.flac,.webm";

const BITS_PER_SAMPLE = 16;
const BYTES_PER_SAMPLE = BITS_PER_SAMPLE / 8;
const WAV_HEADER_BYTES = 44;
const PCM_FORMAT = 1;
const FMT_CHUNK_BYTES = 16;
const INT16_MAX = 0x7fff;
const INT16_MIN = -0x8000;
/** Tolleranza sulla durata (arrotondamenti dei decoder), come nel backend. */
const DURATION_TOLERANCE_SECONDS = 0.05;

/** Media dei canali in un solo canale. Un canale solo torna così com'è. */
export function downmix(channels: readonly Float32Array[]): Float32Array {
  if (channels.length === 0) return new Float32Array(0);
  if (channels.length === 1) return channels[0];
  const length = Math.min(...channels.map((c) => c.length));
  const out = new Float32Array(length);
  for (const channel of channels) {
    for (let i = 0; i < length; i++) out[i] += channel[i];
  }
  for (let i = 0; i < length; i++) out[i] /= channels.length;
  return out;
}

/** WAV PCM 16 bit mono dei campioni (in [-1, 1]; oltre si satura). */
export function encodeWav(samples: Float32Array, sampleRate: number): Uint8Array<ArrayBuffer> {
  const dataBytes = samples.length * BYTES_PER_SAMPLE;
  const buffer = new ArrayBuffer(WAV_HEADER_BYTES + dataBytes);
  const view = new DataView(buffer);
  const ascii = (at: number, text: string) => {
    for (let i = 0; i < text.length; i++) view.setUint8(at + i, text.charCodeAt(i));
  };
  ascii(0, "RIFF");
  view.setUint32(4, WAV_HEADER_BYTES - 8 + dataBytes, true);
  ascii(8, "WAVE");
  ascii(12, "fmt ");
  view.setUint32(16, FMT_CHUNK_BYTES, true);
  view.setUint16(20, PCM_FORMAT, true);
  view.setUint16(22, 1, true);
  view.setUint32(24, sampleRate, true);
  view.setUint32(28, sampleRate * BYTES_PER_SAMPLE, true);
  view.setUint16(32, BYTES_PER_SAMPLE, true);
  view.setUint16(34, BITS_PER_SAMPLE, true);
  ascii(36, "data");
  view.setUint32(40, dataBytes, true);
  for (let i = 0; i < samples.length; i++) {
    const clamped = Math.max(-1, Math.min(1, samples[i]));
    const value = Math.round(clamped * INT16_MAX);
    view.setInt16(WAV_HEADER_BYTES + i * BYTES_PER_SAMPLE, Math.max(INT16_MIN, value), true);
  }
  return new Uint8Array(buffer);
}

/** Errore per un file caricato troppo lungo; `null` se la durata va bene. */
export function durationError(seconds: number): string | null {
  if (!Number.isFinite(seconds) || seconds <= 0) return "Il suono è vuoto.";
  if (seconds > MAX_SOUND_SECONDS + DURATION_TOLERANCE_SECONDS) {
    return `Il suono dura ${formatSeconds(seconds)}: al massimo ${MAX_SOUND_SECONDS} secondi.`;
  }
  return null;
}

/**
 * I campioni di una registrazione, al più `maxSeconds`: il registratore si ferma
 * da solo, ma qualche millisecondo di ritardo non deve farla rifiutare.
 */
export function clipSamples(samples: Float32Array, sampleRate: number, maxSeconds: number): Float32Array {
  const max = Math.floor(maxSeconds * sampleRate);
  return samples.length > max ? samples.subarray(0, max) : samples;
}

/** I campioni di un suono di notifica, al più `MAX_SOUND_SECONDS`. */
export function clipToMax(samples: Float32Array, sampleRate: number): Float32Array {
  return clipSamples(samples, sampleRate, MAX_SOUND_SECONDS);
}

/** "3,2 s": durata per l'interfaccia, un decimale. */
export function formatSeconds(seconds: number): string {
  return `${(Math.round(seconds * 10) / 10).toLocaleString("it-IT", { minimumFractionDigits: 1, maximumFractionDigits: 1 })} s`;
}

/** Errore per un file troppo grande per essere decodificato; `null` se va bene. */
export function fileSizeError(bytes: number): string | null {
  return bytes > MAX_INPUT_FILE_BYTES
    ? `Il file è troppo grande: al massimo ${MAX_INPUT_FILE_BYTES / (1024 * 1024)} MB.`
    : null;
}

/** Il messaggio per un file che non si decodifica. */
export const UNDECODABLE_FILE = "Il file non è un audio leggibile (formati supportati: WAV, MP3, OGG, M4A/AAC).";

/** Il motivo per cui il microfono non si può usare, dal nome dell'errore di `getUserMedia`. */
export function microphoneErrorMessage(errorName: string | undefined): string {
  switch (errorName) {
    case "NotAllowedError":
    case "SecurityError":
      return "Permesso del microfono negato.";
    case "NotFoundError":
    case "OverconstrainedError":
      return "Nessun microfono trovato.";
    case "NotReadableError":
    case "AbortError":
      return "Il microfono è in uso da un'altra app o non risponde.";
    case "Unsupported":
      return "La registrazione non è disponibile in questa finestra.";
    default:
      return "Il microfono non è disponibile.";
  }
}

/** Secondi interi che mancano allo stop automatico di una registrazione iniziata a `since` (ms). */
export function recordingSecondsLeft(since: number, now: number): number {
  const elapsed = Math.max(0, now - since) / 1000;
  return Math.max(0, Math.ceil(MAX_SOUND_SECONDS - elapsed));
}
