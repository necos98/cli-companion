// Predefiniti dei nuovi workspace: lettura, salvataggio e copia in quelli già presenti. Lo stato sta in
// `stores/workspaceDefaults.ts`; qui l'I/O col backend.

import { api } from "../../lib/tauri";
import type { Delivery } from "../../bindings/Delivery";
import type { PermissionMode } from "../../bindings/PermissionMode";
import { normalizeDelivery } from "../../lib/board";
import { report } from "../../lib/errors";
import { workspaceDefaultsStore } from "../../stores/workspaceDefaults";
import { workspacesStore } from "../../stores/workspaces";
import { WORKSPACE_DEFAULTS_SAVE_KEY, trackSave } from "./settingsSave";

const SAVE_SCOPE = "salvataggio dei predefiniti dei nuovi workspace";

/** Legge i predefiniti; l'errore resta nello stato, per la pagina. */
export function loadWorkspaceDefaults(): Promise<void> {
  return api
    .getWorkspaceDefaults()
    .then((d) => workspaceDefaultsStore.loaded(d))
    .catch((e) => {
      workspaceDefaultsStore.failed(String(e));
      report("caricamento dei predefiniti dei nuovi workspace", e);
    });
}

/** Salva il livello dei permessi; l'esito va nella conferma unica delle Impostazioni. */
export function saveDefaultWorkerPermission(mode: PermissionMode): Promise<boolean> {
  return trackSave(
    SAVE_SCOPE,
    async () => workspaceDefaultsStore.loaded(await api.setDefaultWorkerPermission(mode)),
    WORKSPACE_DEFAULTS_SAVE_KEY,
  );
}

/**
 * Salva la consegna intera, normalizzata come nella pagina Consegna del workspace. La consegna si rilegge dallo
 * store quando tocca a questo salvataggio: due cambi ravvicinati non si sovrascrivono.
 */
export function saveDefaultDelivery(patch: Partial<Delivery>): Promise<boolean> {
  return trackSave(
    SAVE_SCOPE,
    async () => {
      const current = workspaceDefaultsStore.getState().defaults;
      if (!current) throw new Error("predefiniti dei nuovi workspace non ancora letti");
      const delivery = normalizeDelivery({ ...current.delivery, ...patch });
      workspaceDefaultsStore.loaded(await api.setDefaultDelivery(delivery));
    },
    WORKSPACE_DEFAULTS_SAVE_KEY,
  );
}

/**
 * Copia i predefiniti in tutti i workspace già presenti. Usa la coda dei predefiniti: un loro cambio ancora in
 * salvataggio finisce prima, così si copiano i valori appena scelti.
 */
export function applyDefaultsToAllWorkspaces(): Promise<boolean> {
  return trackSave(
    "applicazione dei predefiniti a tutti i workspace",
    async () => workspacesStore.reordered(await api.applyWorkspaceDefaults()),
    WORKSPACE_DEFAULTS_SAVE_KEY,
  );
}
