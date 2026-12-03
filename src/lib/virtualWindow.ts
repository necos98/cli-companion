// Finestra di una lista virtualizzata a righe di altezza fissa: quali righe
// disegnare per uno scroll dato. Funzione pura a zero dipendenze, testata con
// `node --test`.

export interface WindowInput {
  scrollTop: number;
  viewportHeight: number;
  rowHeight: number;
  count: number;
  /** Righe in piu' sopra e sotto la finestra, per scorrere senza vuoti. */
  overscan: number;
}

export interface WindowRange {
  /** Primo indice da disegnare. */
  start: number;
  /** Indice dopo l'ultimo da disegnare. */
  end: number;
}

/** Intervallo `[start, end)` delle righe visibili piu' l'overscan, sempre dentro `[0, count]`. */
export function windowRange({ scrollTop, viewportHeight, rowHeight, count, overscan }: WindowInput): WindowRange {
  if (count <= 0 || rowHeight <= 0) return { start: 0, end: 0 };
  const first = Math.floor(Math.max(0, scrollTop) / rowHeight);
  const last = Math.ceil((Math.max(0, scrollTop) + Math.max(0, viewportHeight)) / rowHeight);
  return {
    start: Math.min(count, Math.max(0, first - overscan)),
    end: Math.min(count, Math.max(first + 1, last) + overscan),
  };
}

/** La riga `index` e' disegnata nella finestra `range`. */
export const isRendered = (index: number, range: WindowRange): boolean => index >= range.start && index < range.end;

/**
 * `aria-activedescendant` di una lista virtualizzata: l'id della riga attiva (`<prefix>-<indice>`) solo
 * se la riga e' disegnata, perche' non deve mai puntare a un elemento che non c'e'.
 */
export function activeDescendantId(prefix: string, index: number, range: WindowRange): string | undefined {
  return isRendered(index, range) ? `${prefix}-${index}` : undefined;
}

/** `scrollTop` minimo che rende visibile per intero la riga `index` partendo da `scrollTop`. */
export function scrollTopToReveal(index: number, scrollTop: number, viewportHeight: number, rowHeight: number): number {
  const top = index * rowHeight;
  const bottom = top + rowHeight;
  if (top < scrollTop) return top;
  if (bottom > scrollTop + viewportHeight) return bottom - viewportHeight;
  return scrollTop;
}

/** Il fondo della lista e' vicino (a meno di `thresholdPx`): serve la pagina successiva. */
export function nearBottom(
  scrollTop: number,
  viewportHeight: number,
  totalHeight: number,
  thresholdPx: number,
): boolean {
  return totalHeight - (scrollTop + viewportHeight) <= thresholdPx;
}

/**
 * Riga attiva dopo un tasto di una lista (frecce, Home/End, PageUp/PageDown); `null` se il tasto non
 * navigra. `page` e' quante righe salta PageUp/PageDown. Senza righe, nessuna navigazione.
 */
export function nextListIndex(count: number, current: number, key: string, page: number): number | null {
  if (count <= 0) return null;
  const last = count - 1;
  const clamp = (index: number): number => Math.min(last, Math.max(0, index));
  switch (key) {
    case "ArrowDown":
      return clamp(current + 1);
    case "ArrowUp":
      return clamp(current - 1);
    case "PageDown":
      return clamp(current + Math.max(1, page));
    case "PageUp":
      return clamp(current - Math.max(1, page));
    case "Home":
      return 0;
    case "End":
      return last;
    default:
      return null;
  }
}
