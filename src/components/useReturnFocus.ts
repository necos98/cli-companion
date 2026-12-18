import { useEffect, useRef } from "react";
import type { FocusEvent } from "react";
import { paneHandles } from "../lib/terminalScreen";

/**
 * Quando il riquadro del terminale si chiude mentre ha la tastiera, questa torna al composer:
 * altrimenti andrebbe persa. Ritorna gli ascoltatori da mettere sull'elemento del terminale.
 */
export function useReturnFocus(tabId: string, chatFocused: boolean, peekShown: boolean) {
  const inside = useRef(false);
  useEffect(() => {
    if (peekShown || !chatFocused || !inside.current) return;
    inside.current = false;
    paneHandles.of(tabId).focusComposer?.();
  }, [tabId, chatFocused, peekShown]);
  return {
    onFocus: () => {
      inside.current = true;
    },
    // Senza una destinazione il fuoco non e' andato altrove: il riquadro si sta chiudendo.
    onBlur: (e: FocusEvent) => {
      if (e.relatedTarget !== null) inside.current = false;
    },
  };
}
