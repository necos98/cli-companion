// Dettatura nel composer, collegata all'app: microfono condiviso, decodifica nel
// browser, motore nel backend, bozza del tab. La sequenza è in
// `lib/dictationSession.ts`. Né l'audio né il testo finiscono nei log.

import { api } from "../../lib/tauri";
import { decodeAudio, monoSamples } from "../../lib/audioDecode";
import { chatDrafts } from "../../lib/chatDrafts";
import { composerCarets } from "../../lib/composerCaret";
import { DICTATION_SAMPLE_RATE, dictationInstalled, insertSpoken } from "../../lib/dictation";
import { createDictation } from "../../lib/dictationSession";
import { errorMessage, report } from "../../lib/errors";
import type { DictationStatus } from "../../bindings/DictationStatus";
import { dictationStore } from "../../stores/dictation";
import { findTab, tabsStore } from "../../stores/tabs";
import { uiStore } from "../../stores/ui";
import { microphone } from "../microphone";

/** Rilegge cosa è installato. */
export async function loadDictationStatus(): Promise<DictationStatus> {
  const status = await api.dictationStatus();
  dictationStore.statusLoaded(status);
  return status;
}

/** Rilegge cosa è installato senza farne dipendere altro: un errore resta nel log. */
export function refreshDictationStatus(): void {
  loadDictationStatus().catch((e) => report("lettura dello stato della dettatura", e));
}

function insertIntoDraft(tabId: string, spoken: string): void {
  const { text, caret } = insertSpoken(chatDrafts.get(tabId).text, composerCarets.get(tabId), spoken);
  chatDrafts.update(tabId, (draft) => ({ ...draft, text }));
  composerCarets.place(tabId, caret);
}

const dictation = createDictation({
  store: dictationStore,
  record: microphone.record,
  decode: async (recording) => monoSamples(await decodeAudio(await recording.arrayBuffer(), DICTATION_SAMPLE_RATE)),
  transcribe: api.dictationTranscribe,
  cancelTranscription: () => {
    api.dictationTranscribeCancel().catch((e) => report("annullamento della trascrizione", e));
  },
  onEngineFailure: refreshDictationStatus,
  tabExists: (tabId) => findTab(tabsStore.getState(), tabId) !== undefined,
  insert: insertIntoDraft,
  now: Date.now,
});

/** I tab con il composer in vista: solo lì il microfono può aprirsi. */
const visibleTabs = new Set<string>();

/** Il composer del tab è in vista, finché non si chiama la funzione restituita. */
export function watchDictationTab(tabId: string): () => void {
  visibleTabs.add(tabId);
  return () => {
    visibleTabs.delete(tabId);
    dictation.hidden(tabId);
  };
}

/**
 * Comincia a dettare nel tab. Se manca il motore o il modello propone
 * l'installazione; se qui la dettatura non funziona ne mostra il motivo.
 */
async function startDictation(tabId: string): Promise<void> {
  let status = dictationStore.getState().status;
  if (!status || status.unavailable_reason !== null || !dictationInstalled(status)) {
    try {
      // Può essere cambiato da allora: file rimossi, libreria di sistema installata.
      status = await loadDictationStatus();
    } catch (e) {
      report("lettura dello stato della dettatura", e);
      dictationStore.failed(tabId, errorMessage(e));
      return;
    }
    // Mentre si leggeva lo stato l'utente è andato altrove.
    if (!visibleTabs.has(tabId)) return;
  }
  if (status.unavailable_reason !== null) dictationStore.failed(tabId, status.unavailable_reason);
  else if (!dictationInstalled(status)) uiStore.setDictationInstallOpen(true);
  else dictation.start(tabId);
}

/** Il pulsante del microfono: avvia, ferma e trascrive, o annulla, secondo la fase. */
export function pressDictationButton(tabId: string): void {
  const { phase } = dictationStore.getState();
  if (phase.kind === "idle") void startDictation(tabId);
  else if (phase.tabId !== tabId) return;
  else if (phase.kind === "recording") dictation.stop();
  else dictation.cancel();
}

export const cancelDictation = dictation.cancel;
export const dictationTabClosed = dictation.tabClosed;
