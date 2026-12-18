// Salvataggio delle Impostazioni: ogni modifica passa da qui, così la pagina mostra una sola conferma.

import { errorMessage, report } from "../../lib/errors";
import { SAVED_VISIBLE_MS } from "../../lib/settingsSave";
import { createSerialQueue } from "../../lib/serialQueue";
import { settingsSaveStore } from "../../stores/settingsSave";
import { uiStore } from "../../stores/ui";

let expireTimer: ReturnType<typeof setTimeout> | undefined;

const saveQueue = createSerialQueue();

/** Chiave di coda dei salvataggi di un workspace (impostazioni, consegna, worker in parallelo). */
export const workspaceSaveKey = (workspaceId: string): string => `workspace:${workspaceId}`;

/** Chiave di coda dei salvataggi dei ruoli. */
export const BOTS_SAVE_KEY = "bots";

/** Chiave di coda dei salvataggi dei predefiniti dei nuovi workspace. */
export const WORKSPACE_DEFAULTS_SAVE_KEY = "workspace-defaults";

/** Chiave di coda dei salvataggi delle cartelle di ricerca dei progetti. */
export const SEARCH_FOLDERS_SAVE_KEY = "search-folders";

/**
 * Esegue un salvataggio e ne mostra l'esito nella conferma unica ("Salvato" per un attimo, o l'errore).
 * Torna `true` se è riuscito. Con `queueKey` i salvataggi con la stessa chiave girano uno dopo l'altro e `op` parte
 * solo quando tocca a lui: deve costruire il suo patch leggendo lo store in quel momento, non dal render.
 * Un errore che arriva a Impostazioni chiuse non ha più la conferma in cima alla pagina: va in un avviso.
 */
export async function trackSave(scope: string, op: () => Promise<unknown>, queueKey?: string): Promise<boolean> {
  clearTimeout(expireTimer);
  settingsSaveStore.started();
  try {
    await (queueKey === undefined ? op() : saveQueue.run(queueKey, op));
    settingsSaveStore.succeeded();
    expireTimer = setTimeout(settingsSaveStore.expired, SAVED_VISIBLE_MS);
    return true;
  } catch (e) {
    report(scope, e, { notify: !uiStore.getState().settings.open });
    settingsSaveStore.failed(errorMessage(e));
    return false;
  }
}

/** Azzera la conferma (all'apertura delle Impostazioni). */
export function resetSaveStatus(): void {
  clearTimeout(expireTimer);
  settingsSaveStore.reset();
}
