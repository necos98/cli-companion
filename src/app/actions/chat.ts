import { report } from "../../lib/errors";
import { api } from "../../lib/tauri";
import { runtimeStore } from "../../stores/tabRuntime";
import { paneViewStore } from "../../stores/paneView";
import type { PaneView } from "../../stores/paneView";
import type { PermissionDecision } from "../../lib/tauri";

/**
 * Invia un messaggio all'agente del tab. Ritorna true a invio riuscito; un
 * errore e' mostrato all'utente (il testo resta nel composer).
 */
export async function sendChatMessage(tabId: string, text: string): Promise<boolean> {
  try {
    await api.chatSend(tabId, text);
    // Come l'Invio nel terminale: l'agente ora lavora.
    runtimeStore.userInput(tabId, true);
    return true;
  } catch (e) {
    report("invio del messaggio", e, { notify: true });
    return false;
  }
}

export function interruptChat(tabId: string): void {
  void api.chatInterrupt(tabId).catch((e) => report("interruzione dell'agente", e, { notify: true }));
}

export function replyChatPermission(tabId: string, permissionId: string, decision: PermissionDecision): void {
  void api
    .chatReplyPermission(tabId, permissionId, decision)
    // Come la risposta al dialogo nel terminale: l'agente riprende a lavorare.
    .then(() => runtimeStore.userInput(tabId, true))
    .catch((e) => report("risposta al permesso", e, { notify: true }));
}

/**
 * Sceglie la vista (Terminale o Chat) del pannello di un tab. Il backend la
 * conosce: solo con la chat in vista le richieste di permesso diventano card.
 */
export function choosePaneView(tabId: string, view: PaneView): void {
  paneViewStore.choose(tabId, view);
  void api.chatSetView(tabId, view === "chat").catch((e) => report("cambio di vista della chat", e));
}
