// I messaggi della chat in viaggio, uno per tab: finche' c'e' una voce un altro invio non comincia.
// `held` = trattenuto finche' la sessione non e' pronta, e si puo' ancora annullare.

import { createStore } from "../lib/store.ts";

export type SendPhase = "sending" | "held";

export type ChatSendsState = Readonly<Record<string, SendPhase>>;

export function createChatSendsStore() {
  const store = createStore<ChatSendsState>({});
  const aborts = new Map<string, AbortController>();

  const setPhase = (tabId: string, phase: SendPhase) =>
    store.update((s) => (s[tabId] === phase ? s : { ...s, [tabId]: phase }));

  return {
    ...store,
    /** Comincia l'invio; null se nel tab ce n'e' gia' uno. */
    begin(tabId: string): AbortSignal | null {
      if (aborts.has(tabId)) return null;
      const abort = new AbortController();
      aborts.set(tabId, abort);
      setPhase(tabId, "sending");
      return abort.signal;
    },
    phase: (tabId: string, phase: SendPhase) => {
      if (aborts.has(tabId)) setPhase(tabId, phase);
    },
    /** L'utente non vuole piu' inviare il messaggio trattenuto. Gia' partito: nessun effetto. */
    cancel: (tabId: string) => {
      if (store.getState()[tabId] === "held") aborts.get(tabId)?.abort();
    },
    end(tabId: string): void {
      aborts.delete(tabId);
      store.update((s) => {
        if (!(tabId in s)) return s;
        const { [tabId]: _ended, ...rest } = s;
        return rest;
      });
    },
  };
}

export const chatSendsStore = createChatSendsStore();
