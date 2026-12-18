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
 * lo chiude quando l'agente riprende, cioe' quando cambia la conversazione (`activity`) o il
 * terminale scrive di continuo.
 */
export function useTerminalPeek(tabId: string, waiting: boolean, activity: unknown): TerminalPeek {
  const peek = useStore(terminalPeekStore, (s) => peekOf(s, tabId));
  const busy = useStore(runtimeStore, (s) => s[tabId]?.busy === true);

  useEffect(() => {
    if (!waiting) {
      terminalPeekStore.waiting(tabId, false);
      return;
    }
    const timer = setTimeout(() => terminalPeekStore.waiting(tabId, true), OPEN_DELAY_MS);
    return () => clearTimeout(timer);
  }, [tabId, waiting]);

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
