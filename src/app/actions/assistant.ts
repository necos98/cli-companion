// Il pannello dell'assistente: aprirlo, fare domande, confermare o annullare ciò che chiede. Lo stato vero è nel
// backend e torna con gli eventi `assistant-event`.

import type { AssistantEvent } from "../../bindings/AssistantEvent";
import type { AssistantOrigin } from "../../bindings/AssistantOrigin";
import { errorMessage, report } from "../../lib/errors";
import { api } from "../../lib/tauri";
import { assistantStore } from "../../stores/assistant";
import { trackSave } from "./settingsSave";

/** Rilegge la conversazione, finché non è al passo con gli eventi arrivati intanto. */
export function refreshAssistant(): void {
  api.assistantView().then(
    (view) => {
      assistantStore.viewLoaded(view);
      if (assistantStore.getState().stale) refreshAssistant();
    },
    (e) => {
      report("lettura dell'assistente", e);
      assistantStore.loadFailed(errorMessage(e));
    },
  );
}

export function onAssistantEvent(event: AssistantEvent): void {
  const wasStale = assistantStore.getState().stale;
  assistantStore.eventReceived(event);
  if (!wasStale && assistantStore.getState().stale) refreshAssistant();
}

/** Apre il pannello e prepara la sessione, così la prima risposta arriva in fretta. */
export function openAssistant(): void {
  assistantStore.setOpen(true);
  refreshAssistant();
  api.assistantWarm().catch((e) => report("preparazione dell'assistente", e));
}

export function closeAssistant(): void {
  assistantStore.setOpen(false);
}

export function toggleAssistant(): void {
  if (assistantStore.getState().open) closeAssistant();
  else openAssistant();
}

/** Fa una domanda; quella scritta nel campo si toglie solo se è partita. Dice se è partita. */
export async function askAssistant(text: string, origin: AssistantOrigin = "typed"): Promise<boolean> {
  try {
    await api.assistantAsk(text, origin);
    if (assistantStore.getState().draft.trim() === text.trim()) assistantStore.setDraft("");
    return true;
  } catch (e) {
    report("domanda all'assistente", e, { notify: true });
    return false;
  }
}

const act = (scope: string, op: () => Promise<void>) => () => {
  op().catch((e) => report(scope, e, { notify: true }));
};

export const interruptAssistant = act("interruzione dell'assistente", api.assistantInterrupt);
export const retryAssistant = act("nuovo tentativo dell'assistente", api.assistantRetry);
export const renewAssistant = act("nuova conversazione con l'assistente", api.assistantRenew);

export const confirmRequest = (id: string) => act("conferma della richiesta", () => api.assistantConfirm(id))();
export const cancelRequest = (id: string) => act("annullamento della richiesta", () => api.assistantCancel(id))();

/** Il consenso dell'utente: senza, nulla parte verso il servizio dell'agente. */
export const enableAssistant = (enabled: boolean): Promise<boolean> =>
  trackSave("consenso all'assistente", async () => {
    await api.assistantEnable(enabled);
    refreshAssistant();
  });
