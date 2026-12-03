import { useCallback, useLayoutEffect, useRef, useState } from "react";
import type { FocusEvent, RefObject } from "react";
import { scrollTopToReveal, windowRange } from "../lib/virtualWindow";
import type { WindowRange } from "../lib/virtualWindow";

export interface WindowedList {
  /** Da mettere sul contenitore che scorre. */
  scrollerRef: RefObject<HTMLDivElement>;
  /** Righe da disegnare: `[start, end)`. */
  range: WindowRange;
  /** Da collegare a `onScroll` del contenitore. */
  onScroll: () => void;
  /** Scorre il minimo per rendere visibile la riga `index`. */
  reveal: (index: number) => void;
  /** Quante righe entrano nel contenitore (il salto di PageUp/PageDown). */
  pageSize: () => number;
  /**
   * Da chiamare in `onFocus` del contenitore: arrivando con la tastiera porta in vista la riga attiva
   * (scorsa via col mouse non esisterebbe). Un clic non scorre: la riga cliccata e' gia' in vista.
   */
  revealOnKeyboardFocus: (event: FocusEvent<HTMLDivElement>, activeIndex: number) => void;
}

/**
 * Finestra di una lista a righe di altezza fissa: ne esistono solo quelle visibili piu'
 * `overscan` di margine. Segue lo scorrimento, il ridimensionamento e il cambio di `count`;
 * dopo ognuno chiama `onSync` (es. per chiedere la pagina successiva vicino al fondo).
 */
export function useWindowedList(
  count: number,
  rowHeight: number,
  overscan: number,
  onSync?: (scroller: HTMLDivElement) => void,
): WindowedList {
  const scrollerRef = useRef<HTMLDivElement>(null);
  const [range, setRange] = useState<WindowRange>({ start: 0, end: 0 });

  const sync = useCallback(() => {
    const scroller = scrollerRef.current;
    if (!scroller) return;
    const next = windowRange({
      scrollTop: scroller.scrollTop,
      viewportHeight: scroller.clientHeight,
      rowHeight,
      count,
      overscan,
    });
    // Lo stato cambia solo se cambia la finestra: scorrere dentro la stessa riga non ridisegna nulla.
    setRange((prev) => (prev.start === next.start && prev.end === next.end ? prev : next));
    onSync?.(scroller);
  }, [count, rowHeight, overscan, onSync]);

  useLayoutEffect(() => {
    sync();
    const scroller = scrollerRef.current;
    if (!scroller || typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(sync);
    observer.observe(scroller);
    return () => observer.disconnect();
  }, [sync]);

  const reveal = useCallback(
    (index: number) => {
      const scroller = scrollerRef.current;
      if (!scroller) return;
      scroller.scrollTop = scrollTopToReveal(index, scroller.scrollTop, scroller.clientHeight, rowHeight);
    },
    [rowHeight],
  );

  const pageSize = useCallback(() => {
    const scroller = scrollerRef.current;
    return scroller ? Math.floor(scroller.clientHeight / rowHeight) : 1;
  }, [rowHeight]);

  const revealOnKeyboardFocus = useCallback(
    (event: FocusEvent<HTMLDivElement>, activeIndex: number) => {
      if (event.target !== event.currentTarget || activeIndex < 0) return;
      if (event.currentTarget.matches(":focus-visible")) reveal(activeIndex);
    },
    [reveal],
  );

  return { scrollerRef, range, onScroll: sync, reveal, pageSize, revealOnKeyboardFocus };
}
