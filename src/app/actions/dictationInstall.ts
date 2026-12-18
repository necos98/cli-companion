// Installazione della dettatura e sue impostazioni (App › Generale). Il download
// parte solo da `installDictation`, chiamata dal dialogo che ne mostra
// dimensione e origine.

import { Channel } from "@tauri-apps/api/core";
import { api } from "../../lib/tauri";
import { DICTATION_READY } from "../../lib/dictation";
import { errorMessage, report } from "../../lib/errors";
import { noticeStore } from "../../lib/notices";
import type { DictationInstallProgress } from "../../bindings/DictationInstallProgress";
import type { DictationModel } from "../../bindings/DictationModel";
import type { DictationSettings } from "../../bindings/DictationSettings";
import { dictationStore } from "../../stores/dictation";
import { uiStore } from "../../stores/ui";
import { refreshDictationStatus } from "./dictation";
import { trackSave } from "./settingsSave";

/** Chiave di coda dei salvataggi della dettatura. */
const DICTATION_SAVE_KEY = "dictation";

export function openDictationInstall(): void {
  uiStore.setDictationInstallOpen(true);
}

/** Chiude il dialogo; un download in corso continua e si ritrova riaprendolo. */
export function closeDictationInstall(): void {
  uiStore.setDictationInstallOpen(false);
}

/** Scarica e installa `model` (e il motore, se manca) e lo rende quello in uso. */
export async function installDictation(model: DictationModel): Promise<void> {
  if (dictationStore.getState().install) return;
  dictationStore.installStarted(model);
  const channel = new Channel<DictationInstallProgress>();
  channel.onmessage = dictationStore.installAdvanced;
  try {
    const installed = await api.dictationInstall(model, channel);
    if (installed) {
      dictationStore.statusLoaded(installed);
      if (installed.settings.model !== model) {
        dictationStore.statusLoaded(await api.dictationSettingsSet({ ...installed.settings, model }));
      }
      // Con il dialogo aperto lo dice lui.
      if (!uiStore.getState().dictationInstallOpen) {
        noticeStore.push({ key: "dictation:installed", level: "success", text: DICTATION_READY });
      }
    }
    dictationStore.installEnded(null);
  } catch (e) {
    report("installazione della dettatura", e, { notify: !uiStore.getState().dictationInstallOpen });
    dictationStore.installEnded(errorMessage(e));
    refreshDictationStatus();
  }
}

/** Annulla il download in corso: il backend elimina i file parziali. */
export function cancelDictationInstall(): void {
  api
    .dictationInstallCancel()
    .catch((e) => report("annullamento dell'installazione della dettatura", e, { notify: true }));
}

export function changeDictationSettings(patch: Partial<DictationSettings>): Promise<boolean> {
  return trackSave(
    "salvataggio della dettatura",
    async () => {
      const current = dictationStore.getState().status?.settings;
      if (!current) throw new Error("impostazioni della dettatura non ancora lette");
      dictationStore.statusLoaded(await api.dictationSettingsSet({ ...current, ...patch }));
    },
    DICTATION_SAVE_KEY,
  );
}

/** Libera lo spazio di un modello (e del motore, se era l'ultimo). */
export function removeDictationModel(model: DictationModel): Promise<boolean> {
  return trackSave(
    "rimozione dei file della dettatura",
    async () => dictationStore.statusLoaded(await api.dictationRemove(model)),
    DICTATION_SAVE_KEY,
  );
}
