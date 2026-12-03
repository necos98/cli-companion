/**
 * Chat dei tab sopravvissute al rimontaggio della loro vista e ai cambi di
 * vista (Terminale <-> Chat): lo stato non vive nel componente, cosi' tornare
 * alla chat non perde i messaggi arrivati nel frattempo.
 *
 * L'apertura parte alla prima sottoscrizione; la voce continua ad applicare gli
 * eventi anche senza sottoscrittori. Il backend manda sempre per primo uno
 * `Snapshot`. Una chat chiusa dalla sorgente (`closed`) si riapre alla
 * sottoscrizione successiva, come al cambio di agente. Logica pura: apertura e chiusura sono iniettate.
 */

import type { ChatEvent } from "../bindings/ChatEvent.ts";
import type { ChatFeatures } from "../bindings/ChatFeatures.ts";
import { applyChatEvent, EMPTY_CHAT } from "./chatState.ts";
import type { ChatViewState } from "./chatState.ts";
import { errorMessage } from "./errors.ts";

export type ChatStatus = "loading" | "ready" | "error";

/** Fotografia immutabile della chat di un tab (nuovo oggetto a ogni cambio). */
export interface ChatSessionView {
  status: ChatStatus;
  error: string | null;
  features: ChatFeatures | null;
  chat: ChatViewState;
}

const LOADING_VIEW: ChatSessionView = { status: "loading", error: null, features: null, chat: EMPTY_CHAT };

export interface ChatKeeperDeps {
  /** Apre la chat del tab: `deliver` riceve ogni evento, in ordine. */
  open: (tabId: string, agentId: string, deliver: (event: ChatEvent) => void) => Promise<ChatFeatures>;
  /** Chiude la chat del tab nel backend (idempotente). */
  close: (tabId: string) => Promise<void>;
  /** Errore di una chiusura: non si ignora mai. */
  onError: (scope: string, err: unknown) => void;
}

interface Entry {
  agentId: string;
  view: ChatSessionView;
  listeners: Set<() => void>;
  /** Apertura in corso o conclusa (mai rifiutata): la chiusura la aspetta. */
  settled: Promise<void>;
}

export interface ChatKeeper {
  /** Segue la chat del tab (aprendola se serve); un agente diverso o una chat chiusa la riapre. Ritorna la disiscrizione. */
  subscribe: (tabId: string, agentId: string, listener: () => void) => () => void;
  get: (tabId: string) => ChatSessionView;
  /** Riapre una chat la cui apertura e' fallita. */
  retry: (tabId: string) => void;
  /** Toglie la voce del tab e chiude la chat nel backend. */
  close: (tabId: string) => void;
}

export function createChatKeeper(deps: ChatKeeperDeps): ChatKeeper {
  const entries = new Map<string, Entry>();

  const setView = (entry: Entry, view: ChatSessionView) => {
    if (view === entry.view) return;
    entry.view = view;
    for (const listener of [...entry.listeners]) {
      if (entry.listeners.has(listener)) listener();
    }
  };

  const closeBackend = (tabId: string, previous: Promise<void>) =>
    previous.then(() => deps.close(tabId)).catch((e) => deps.onError("chiusura della chat", e));

  /** Avvia l'apertura di `entry`; gli eventi di un'apertura scartata si ignorano. */
  const start = (tabId: string, entry: Entry, after: Promise<void>) => {
    const current = () => entries.get(tabId) === entry && entry.settled === settled;
    const deliver = (event: ChatEvent) => {
      if (current()) setView(entry, { ...entry.view, chat: applyChatEvent(entry.view.chat, event) });
    };
    const settled: Promise<void> = after
      .then(() => (current() ? deps.open(tabId, entry.agentId, deliver) : undefined))
      .then(
        (features) => {
          if (current() && features) setView(entry, { ...entry.view, status: "ready", error: null, features });
        },
        (err) => {
          if (current()) setView(entry, { ...entry.view, status: "error", error: errorMessage(err) });
        },
      );
    entry.settled = settled;
  };

  const create = (tabId: string, agentId: string, after: Promise<void>): Entry => {
    const entry: Entry = { agentId, view: LOADING_VIEW, listeners: new Set(), settled: after };
    entries.set(tabId, entry);
    start(tabId, entry, after);
    return entry;
  };

  const subscribe = (tabId: string, agentId: string, listener: () => void): (() => void) => {
    let entry = entries.get(tabId);
    if (entry && (entry.agentId !== agentId || entry.view.chat.closed)) {
      // Agente cambiato o sorgente chiusa: la chat precedente si chiude e se ne apre una nuova.
      const previous = entry;
      entries.delete(tabId);
      entry = create(tabId, agentId, closeBackend(tabId, previous.settled));
    }
    entry ??= create(tabId, agentId, Promise.resolve());
    entry.listeners.add(listener);
    const own = entry;
    return () => void own.listeners.delete(listener);
  };

  const retry = (tabId: string) => {
    const entry = entries.get(tabId);
    if (entry?.view.status !== "error") return;
    entry.view = LOADING_VIEW;
    start(tabId, entry, Promise.resolve());
    for (const listener of [...entry.listeners]) listener();
  };

  const close = (tabId: string) => {
    const entry = entries.get(tabId);
    if (!entry) return;
    entries.delete(tabId);
    void closeBackend(tabId, entry.settled);
  };

  return { subscribe, get: (tabId) => entries.get(tabId)?.view ?? LOADING_VIEW, retry, close };
}
