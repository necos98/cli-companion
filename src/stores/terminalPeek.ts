// Il riquadro del terminale dentro la chat, per tab: si apre da solo quando l'agente si ferma su
// qualcosa a cui si risponde solo li', si chiude quando l'attesa finisce, e l'utente puo' aprirlo e
// chiuderlo quando vuole. Ogni transizione ritorna lo stesso stato se non cambia nulla.

import { createStore } from "../lib/store.ts";

export interface TerminalPeek {
  open: boolean;
  /** L'agente aspetta una risposta nel terminale. */
  waiting: boolean;
  /**
   * Tasti premuti nel riquadro per rispondere a un hook. Il primo toglie l'attesa dallo stato
   * dell'agente, ma il dialogo puo' averne bisogno di altri: resta aperto finche' l'agente riprende.
   */
  keys: number;
}

export type TerminalPeekState = Readonly<Record<string, TerminalPeek>>;

const CLOSED: TerminalPeek = { open: false, waiting: false, keys: 0 };

export const peekOf = (s: TerminalPeekState, tabId: string): TerminalPeek => s[tabId] ?? CLOSED;

/** Si sta rispondendo a un dialogo che forse non e' finito. */
export const isAnswering = (peek: TerminalPeek): boolean => peek.open && peek.keys > 0;

function change(s: TerminalPeekState, tabId: string, next: TerminalPeek): TerminalPeekState {
  const prev = peekOf(s, tabId);
  if (prev.open === next.open && prev.waiting === next.waiting && prev.keys === next.keys) return s;
  if (!next.open && !next.waiting) return forgetPeek(s, tabId);
  return { ...s, [tabId]: next };
}

/** Un'attesa comincia (il riquadro si apre, una volta sola) o finisce. */
export function setPeekWaiting(s: TerminalPeekState, tabId: string, waiting: boolean): TerminalPeekState {
  const peek = peekOf(s, tabId);
  if (peek.waiting === waiting) return s;
  if (waiting) return change(s, tabId, { open: true, waiting, keys: 0 });
  return change(s, tabId, { ...peek, waiting, open: peek.open && peek.keys > 0 });
}

/** L'utente apre o chiude il riquadro. */
export function togglePeek(s: TerminalPeekState, tabId: string, open: boolean): TerminalPeekState {
  return change(s, tabId, { ...peekOf(s, tabId), open, keys: 0 });
}

/** Un tasto nel terminale; `answers` = l'agente aspettava una risposta a un suo hook. */
export function peekTyped(s: TerminalPeekState, tabId: string, answers: boolean): TerminalPeekState {
  const peek = peekOf(s, tabId);
  if (!peek.open || (peek.keys === 0 && !answers)) return s;
  return change(s, tabId, { ...peek, keys: peek.keys + 1 });
}

/** L'agente ha ripreso: la risposta e' arrivata. */
export function peekSettled(s: TerminalPeekState, tabId: string): TerminalPeekState {
  const peek = peekOf(s, tabId);
  if (peek.keys === 0) return s;
  return change(s, tabId, { ...peek, keys: 0, open: peek.waiting });
}

export function forgetPeek(s: TerminalPeekState, tabId: string): TerminalPeekState {
  if (!(tabId in s)) return s;
  const { [tabId]: _removed, ...rest } = s;
  return rest;
}

export function createTerminalPeekStore() {
  const store = createStore<TerminalPeekState>({});
  return {
    ...store,
    waiting: (tabId: string, waiting: boolean) => store.update((s) => setPeekWaiting(s, tabId, waiting)),
    toggle: (tabId: string, open: boolean) => store.update((s) => togglePeek(s, tabId, open)),
    typed: (tabId: string, answers: boolean) => store.update((s) => peekTyped(s, tabId, answers)),
    settled: (tabId: string) => store.update((s) => peekSettled(s, tabId)),
    forget: (tabId: string) => store.update((s) => forgetPeek(s, tabId)),
  };
}

export const terminalPeekStore = createTerminalPeekStore();
