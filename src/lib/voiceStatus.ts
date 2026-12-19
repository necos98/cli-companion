// Cosa manca per parlare con l'assistente, e i testi delle sue impostazioni. Puro.

import type { VoiceMode } from "../bindings/VoiceMode.ts";
import type { VoiceStatus } from "../bindings/VoiceStatus.ts";

export const voiceInstalled = (status: VoiceStatus): boolean => status.components.every((c) => c.installed);

/** Byte ancora da scaricare. */
export const voiceDownloadBytes = (status: VoiceStatus): number =>
  status.components.reduce((sum, c) => sum + (c.installed ? 0 : c.bytes), 0);

export const NO_VOICE =
  "Su questo PC manca una voce italiana: aggiungila da Impostazioni di Windows › Data/ora e lingua › Voce.";

/** Perché la conversazione non può partire, se l'installazione non basta. */
export const voiceProblem = (status: VoiceStatus): string | null =>
  status.unavailable_reason ?? (status.speaking_voice === null ? NO_VOICE : null);

export const VOICE_READY = "Voce pronta: premi il microfono nel pannello Assistente e parla.";

export const VOICE_MODES: Record<VoiceMode, { label: string; help: string }> = {
  dialogue: { label: "Conversazione continua", help: "Parli e ascolti a turni: capisce da solo quando hai finito." },
  hold: {
    label: "Tieni premuto per parlare",
    help: "Ti ascolta solo mentre tieni premuto il pulsante o la scorciatoia.",
  },
};

export const PREVIEW_TEXT = "Ciao, sono l'assistente di cli-companion. Ti leggo le risposte con questa voce.";
