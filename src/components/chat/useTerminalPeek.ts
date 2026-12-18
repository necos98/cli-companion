import { useEffect, useRef } from "react";
import { useStore } from "../../hooks/useStore";
import { runtimeStore } from "../../stores/tabRuntime";
import { peekOf, terminalPeekStore } from "../../stores/terminalPeek";
import type { TerminalPeek } from "../../stores/terminalPeek";

/** Un'attesa piu' breve (la scheda di un permesso arriva poco dopo il suo avviso) non apre nulla. */
const OPEN_DELAY_MS = 400;
/** Un tasto ridisegna il dialogo per un attimo; l'output che continua e' l'agente che lavora. */
const WORKING_AFTER_MS = 3000;

/**
 * Il riquadro del terminale sotto la chat del tab: lo apre quando comincia un'attesa (`waiting`) e
 * lo chiude quando finisce. Se la fine dell'attesa e' una prova (`certain`) non serve altro; altrimenti,
 * dopo un tasto, si aspetta che l'agente riprenda: cambia la conversazione (`activity`) o il terminale
 * scrive di continuo. Finche' l'attesa dura nessuno dei due lo chiude.
 */
export function useTerminalPeek(tabId: string, waiting: boolean, certain: boolean, activity: unknown): TerminalPeek {
  const peek = useStore(terminalPeekStore, (s) => peekOf(s, tabId));
  const busy = useStore(runtimeStore, (s) => s[tabId]?.busy === true);

  useEffect(() => {
    if (!waiting) {
      terminalPeekStore.waiting(tabId, false);
      if (certain) terminalPeekStore.settled(tabId);
      return;
    }
    const timer = setTimeout(() => terminalPeekStore.waiting(tabId, true), OPEN_DELAY_MS);
    return () => clearTimeout(timer);
  }, [tabId, waiting, certain]);

  const seen = useRef(activity);
  useEffect(() => {
    if (seen.current === activity) return;
    seen.current = activity;
    terminalPeekStore.settled(tabId);
  }, [tabId, activity]);

  useEffect(() => {
    if (peek.keys === 0 || !busy) return;
    const timer = setTimeout(() => terminalPeekStore.settled(tabId), WORKING_AFTER_MS);
    return () => clearTimeout(timer);
  }, [tabId, peek.keys, busy]);

  return peek;
}
