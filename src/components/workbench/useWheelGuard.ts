import { useEffect } from "react";
import type { RefObject } from "react";

/**
 * Nella dashboard la rotella sopra un terminale è sempre del terminale: arrivato in fondo alla sua cronologia non passa
 * alla pagina, che scorre sopra le intestazioni, con la barra a destra e con i pulsanti in alto. xterm riceve l'evento
 * prima (è più interno) e qui si toglie solo ciò che ne resterebbe per il browser. Ascoltatore nativo perché quelli di
 * React sulla rotella sono passivi.
 */
export function useWheelGuard(ref: RefObject<HTMLElement | null>, shown: boolean): void {
  useEffect(() => {
    const el = ref.current;
    if (!shown || !el) return;
    const keep = (e: WheelEvent) => {
      // Ctrl+rotella è lo zoom, non uno scorrimento.
      if (!e.ctrlKey && e.target instanceof Element && e.target.closest(".xterm")) e.preventDefault();
    };
    el.addEventListener("wheel", keep, { passive: false });
    return () => el.removeEventListener("wheel", keep);
  }, [ref, shown]);
}
