import { useLayoutEffect } from "react";
import type { RefObject } from "react";
import { dashboardStore } from "../../stores/dashboard";

/** Margine interno della griglia (3px per lato, `inset-[3px]`). */
const GRID_INSET = 6;

/**
 * Misura lo spazio della griglia mentre la dashboard è aperta. La misura è quella del contenitore con la sua barra di
 * scorrimento: non dipende da quanto è lungo il contenuto, quindi non può rincorrere sé stessa.
 */
export function useDashboardViewport(ref: RefObject<HTMLElement | null>, shown: boolean): void {
  useLayoutEffect(() => {
    const el = ref.current;
    if (!shown || !el) return;
    const measure = () =>
      dashboardStore.resize({ width: el.offsetWidth - GRID_INSET, height: el.offsetHeight - GRID_INSET });
    // Subito, prima che il browser disegni: la griglia nasce già con le misure giuste.
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(el);
    return () => observer.disconnect();
  }, [ref, shown]);
}
