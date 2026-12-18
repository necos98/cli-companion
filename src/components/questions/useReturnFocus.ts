import { useCallback, useEffect, useRef } from "react";
import { paneHandles } from "../../lib/terminalScreen";

/**
 * Una scheda sparisce quando si risponde, e la tastiera con lei: la funzione ritornata dice che
 * si sta rispondendo, e allo smontaggio il fuoco torna al composer del tab, se non e' gia' altrove.
 */
export function useReturnFocus(tabId: string): (answered: boolean) => void {
  const pending = useRef(false);
  useEffect(
    () => () => {
      if (pending.current && document.activeElement === document.body) paneHandles.of(tabId).focusComposer?.();
    },
    [tabId],
  );
  return useCallback((answered: boolean) => {
    pending.current = answered;
  }, []);
}
