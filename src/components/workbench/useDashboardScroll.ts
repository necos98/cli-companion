import { useLayoutEffect, useRef } from "react";
import type { RefObject } from "react";
import { useDashboardView } from "../../hooks/useDashboard";
import { followScroll, spanOf } from "../../lib/dashboardGrid";
import type { Span } from "../../lib/dashboardGrid";
import type { DashboardView } from "../../stores/dashboard";

/** Il riquadro con la tastiera, dove sta nel contenuto e se uno era ingrandito. */
interface Seen {
  key: string;
  span: Span;
  maximizedKey: string | null;
}

function seenIn(view: DashboardView, viewportHeight: number): Seen | null {
  const { activeKey: key, maximizedKey } = view;
  const rect = key === null ? null : view.panes[key].rect;
  if (key === null || rect === null) return null;
  return { key, span: spanOf(rect, view.height ?? viewportHeight), maximizedKey };
}

/** Quando la griglia cambia tiene fermo sullo schermo il riquadro con la tastiera (vedi `followScroll`). */
export function useDashboardScroll(ref: RefObject<HTMLElement | null>, shown: boolean): void {
  const view = useDashboardView();
  const seen = useRef<Seen | null>(null);

  useLayoutEffect(() => {
    const el = ref.current;
    if (!shown || !el) {
      seen.current = null;
      return;
    }
    const prev = seen.current;
    const now = seenIn(view, el.clientHeight);
    // Nessuno con la tastiera: il prossimo che la riceve lo sceglie l'utente, che lo vede già.
    if (now === null) return;
    seen.current = now;
    const sameGrid = prev?.maximizedKey === now.maximizedKey;
    // Un altro riquadro attivo: la pagina non si muove sotto il clic (la scorciatoia lo porta in vista da sé).
    if (prev !== null && sameGrid && prev.key !== now.key) return;
    el.scrollTop = followScroll(prev !== null && sameGrid ? prev.span : null, now.span, el.scrollTop, el.clientHeight);
  }, [ref, shown, view]);
}
