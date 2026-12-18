// Dettatura vocale: cosa è installato, la dettatura in corso (una in tutta
// l'app, legata al tab da cui è partita), l'ultimo problema da mostrare e
// l'installazione. Funzioni pure + archivio. Il testo dettato non passa di qui.

import { createStore } from "../lib/store.ts";
import type { DictationInstallProgress } from "../bindings/DictationInstallProgress.ts";
import type { DictationModel } from "../bindings/DictationModel.ts";
import type { DictationStatus } from "../bindings/DictationStatus.ts";

export type DictationPhase =
  | { kind: "idle" }
  /** In attesa del permesso del microfono. */
  | { kind: "requesting"; tabId: string }
  /** `since`: inizio della registrazione (ms). */
  | { kind: "recording"; tabId: string; since: number }
  | { kind: "transcribing"; tabId: string };

export interface DictationInstall {
  model: DictationModel;
  /** `null` finché il backend non manda il primo avanzamento. */
  progress: DictationInstallProgress | null;
}

export interface DictationState {
  /** `null` finché non si è letto dal backend. */
  status: DictationStatus | null;
  phase: DictationPhase;
  /** Perché l'ultima dettatura di un tab non ha dato testo. */
  problem: { tabId: string; message: string } | null;
  install: DictationInstall | null;
  installError: string | null;
}

const IDLE: DictationPhase = { kind: "idle" };

export const INITIAL_DICTATION: DictationState = {
  status: null,
  phase: IDLE,
  problem: null,
  install: null,
  installError: null,
};

export function statusLoaded(s: DictationState, status: DictationStatus): DictationState {
  return { ...s, status };
}

/** Una fase nuova toglie il problema precedente. */
export function phaseChanged(s: DictationState, phase: DictationPhase): DictationState {
  return { ...s, phase, problem: null };
}

export function dictationEnded(s: DictationState): DictationState {
  return s.phase.kind === "idle" ? s : { ...s, phase: IDLE };
}

/** La dettatura del tab finisce (o non parte) per un problema da mostrare. */
export function dictationFailed(s: DictationState, tabId: string, message: string): DictationState {
  return { ...s, phase: IDLE, problem: { tabId, message } };
}

/** Il problema del tab è stato letto, o il tab non c'è più. */
export function problemDismissed(s: DictationState, tabId: string): DictationState {
  return s.problem?.tabId === tabId ? { ...s, problem: null } : s;
}

export function installStarted(s: DictationState, model: DictationModel): DictationState {
  return { ...s, install: { model, progress: null }, installError: null };
}

/** Un avanzamento arrivato dopo la fine non riapre l'installazione. */
export function installAdvanced(s: DictationState, progress: DictationInstallProgress): DictationState {
  return s.install ? { ...s, install: { ...s.install, progress } } : s;
}

/** L'installazione è finita, annullata (senza errore) o fallita. */
export function installEnded(s: DictationState, error: string | null): DictationState {
  return { ...s, install: null, installError: error };
}

export function createDictationStore() {
  const store = createStore<DictationState>(INITIAL_DICTATION);
  return {
    ...store,
    statusLoaded: (status: DictationStatus) => store.update((s) => statusLoaded(s, status)),
    phaseChanged: (phase: DictationPhase) => store.update((s) => phaseChanged(s, phase)),
    ended: () => store.update(dictationEnded),
    failed: (tabId: string, message: string) => store.update((s) => dictationFailed(s, tabId, message)),
    problemDismissed: (tabId: string) => store.update((s) => problemDismissed(s, tabId)),
    installStarted: (model: DictationModel) => store.update((s) => installStarted(s, model)),
    installAdvanced: (progress: DictationInstallProgress) => store.update((s) => installAdvanced(s, progress)),
    installEnded: (error: string | null) => store.update((s) => installEnded(s, error)),
  };
}

export type DictationStore = ReturnType<typeof createDictationStore>;

export const dictationStore = createDictationStore();
