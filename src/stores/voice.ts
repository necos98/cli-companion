// La conversazione a voce: cosa è installato, cosa sta succedendo e quanto riceve il microfono. Funzioni pure + archivio.

import type { InstallProgress } from "../bindings/InstallProgress.ts";
import type { VoiceStatus } from "../bindings/VoiceStatus.ts";
import { createStore } from "../lib/store.ts";
import type { VoiceShown } from "../lib/voice/types.ts";

/** Tacche dell'indicatore del microfono: fra una e l'altra non si ridisegna nulla. */
const LEVEL_STEPS = 10;

export interface VoiceState extends VoiceShown {
  /** `null` finché non si è letto dal backend. */
  status: VoiceStatus | null;
  /** Dialogo che propone e segue l'installazione. */
  installOpen: boolean;
  /** Installazione in corso; `progress` è `null` finché non arriva il primo avanzamento. */
  install: { progress: InstallProgress | null } | null;
  installError: string | null;
}

export const INITIAL_VOICE: VoiceState = {
  phase: "off",
  heard: null,
  notice: null,
  interruptible: true,
  status: null,
  installOpen: false,
  install: null,
  installError: null,
};

/** Un avanzamento arrivato dopo la fine non riapre l'installazione. */
export function installAdvanced(s: VoiceState, progress: InstallProgress): VoiceState {
  return s.install ? { ...s, install: { progress } } : s;
}

/** L'installazione è finita, annullata (senza errore) o fallita. */
export function installEnded(s: VoiceState, installError: string | null): VoiceState {
  return { ...s, install: null, installError };
}

export function createVoiceStore() {
  const store = createStore<VoiceState>(INITIAL_VOICE);
  const level = createStore(0);
  return {
    ...store,
    /** Quanto riceve il microfono, da 0 a 1: a parte, perché cambia molte volte al secondo. */
    level,
    levelChanged: (value: number) => level.set(Math.round(value * LEVEL_STEPS) / LEVEL_STEPS),
    show: (patch: Partial<VoiceShown>) => store.update((s) => ({ ...s, ...patch })),
    statusLoaded: (status: VoiceStatus) => store.update((s) => ({ ...s, status })),
    setInstallOpen: (installOpen: boolean) => store.update((s) => ({ ...s, installOpen })),
    installStarted: () => store.update((s) => ({ ...s, install: { progress: null }, installError: null })),
    installAdvanced: (progress: InstallProgress) => store.update((s) => installAdvanced(s, progress)),
    installEnded: (error: string | null) => store.update((s) => installEnded(s, error)),
  };
}

export const voiceStore = createVoiceStore();
