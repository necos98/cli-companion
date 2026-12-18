// Geometria della dashboard dei terminali: quante colonne, quanto è alto il contenuto e dove resta lo
// scorrimento quando la griglia cambia. Funzioni pure a zero dipendenze, importabili dall'app e dai test.

import { gridDims, gridRects } from "./layout.ts";
import type { Rect } from "./layout.ts";

/** Larghezza minima di un riquadro (px): circa 80 colonne del font del terminale, con bordi e barra di scorrimento. */
export const MIN_PANE_WIDTH = 660;
/** Altezza minima di un riquadro (px): l'intestazione e una quindicina di righe. */
export const MIN_PANE_HEIGHT = 340;
/** Spazio tenuto per la barra di scorrimento della pagina (px): le colonne non cambiano quando compare. */
const PAGE_SCROLLBAR = 18;

/** Spazio a disposizione della griglia (px). */
export interface Viewport {
  width: number;
  height: number;
}

export interface DashboardGrid {
  cols: number;
  rows: number;
  /** Rettangoli in percentuale del contenuto, nell'ordine dei terminali. */
  rects: Rect[];
  /** Altezza del contenuto (px); `null` = quella dell'area, senza scorrere. */
  height: number | null;
}

/**
 * Colonne per `count` riquadri. Si parte dalla griglia quadrata dei workspace, entro la larghezza minima; se le righe
 * non stanno nell'altezza si aggiungono colonne finché ce n'è posto, così si scorre il meno possibile.
 */
function columnsFor(count: number, viewport: Viewport): number {
  const widest = Math.max(1, Math.floor((viewport.width - PAGE_SCROLLBAR) / MIN_PANE_WIDTH));
  let cols = Math.min(gridDims(count).cols, widest);
  while (cols < Math.min(widest, count) && Math.ceil(count / cols) * MIN_PANE_HEIGHT > viewport.height) cols += 1;
  return cols;
}

/** Griglia di `count` terminali: riempie l'area finché i riquadri stanno nella misura minima, poi si allunga. */
export function dashboardGrid(count: number, viewport: Viewport | null): DashboardGrid {
  if (count < 1) return { cols: 0, rows: 0, rects: [], height: null };
  const cols = viewport === null ? gridDims(count).cols : columnsFor(count, viewport);
  const rows = Math.ceil(count / cols);
  const needed = rows * MIN_PANE_HEIGHT;
  return {
    cols,
    rows,
    rects: gridRects(count, cols),
    height: viewport !== null && needed > viewport.height ? needed : null,
  };
}

/** Un riquadro nel contenuto che scorre (px). */
export interface Span {
  top: number;
  height: number;
}

/** Dove sta un rettangolo in percentuale in un contenuto alto `contentHeight` pixel. */
export function spanOf(rect: Rect, contentHeight: number): Span {
  return { top: (rect.top * contentHeight) / 100, height: (rect.height * contentHeight) / 100 };
}

const isInView = (span: Span, scrollTop: number, viewportHeight: number): boolean =>
  span.top < scrollTop + viewportHeight && span.top + span.height > scrollTop;

/** Lo scorrimento più vicino a `scrollTop` che mostra tutto il riquadro (la sua cima, se è più alto dell'area). */
function nearestScroll(span: Span, scrollTop: number, viewportHeight: number): number {
  const lowest = Math.max(0, span.top + span.height - viewportHeight);
  return Math.min(Math.max(scrollTop, lowest), span.top);
}

/**
 * Scorrimento dopo un cambio della griglia. Il riquadro con la tastiera resta dov'era sullo schermo, così un terminale
 * che si apre o si chiude non lo porta via mentre si scrive; uno già fuori vista non trascina la pagina. Senza una
 * posizione precedente (dashboard appena aperta, o di ritorno da un riquadro ingrandito) lo si porta in vista.
 */
export function followScroll(prev: Span | null, next: Span, scrollTop: number, viewportHeight: number): number {
  if (prev === null) return nearestScroll(next, scrollTop, viewportHeight);
  const still = prev.top === next.top && prev.height === next.height;
  if (still || !isInView(prev, scrollTop, viewportHeight)) return scrollTop;
  return nearestScroll(next, scrollTop + next.top - prev.top, viewportHeight);
}
