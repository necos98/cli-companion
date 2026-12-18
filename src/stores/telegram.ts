// Collegamento con Telegram (pagina App › Telegram). Funzioni pure + archivio. Il token non passa di qui.

import { createStore } from "../lib/store.ts";
import type { TelegramStatus } from "../bindings/TelegramStatus.ts";

export interface TelegramState {
  /** `null` finché non si è letto dal backend. */
  status: TelegramStatus | null;
  /** Perché la prima lettura non è riuscita. */
  loadError: string | null;
}

export const INITIAL_TELEGRAM: TelegramState = { status: null, loadError: null };

/** Eventi e risposte ai comandi arrivano in ordine sparso: vale la revisione più alta. */
export function statusReceived(s: TelegramState, status: TelegramStatus): TelegramState {
  if (s.status && s.status.revision >= status.revision) return s;
  return { status, loadError: null };
}

export function loadFailed(s: TelegramState, loadError: string): TelegramState {
  return { ...s, loadError };
}

export function createTelegramStore() {
  const store = createStore<TelegramState>(INITIAL_TELEGRAM);
  return {
    ...store,
    statusReceived: (status: TelegramStatus) => store.update((s) => statusReceived(s, status)),
    loadFailed: (error: string) => store.update((s) => loadFailed(s, error)),
  };
}

export const telegramStore = createTelegramStore();
