import { useEffect, useRef } from "react";
import { currentDashboard } from "../../app/dashboard";
import { useDashboardShown } from "../../hooks/useDashboard";
import { useOverlayShown } from "../../hooks/useView";
import DashboardBar from "./DashboardBar";
import TerminalGrid from "./TerminalGrid";

/**
 * Nessun terminale tiene la tastiera se l'utente non vede che è sua: sotto un'altra vista, o aprendo la dashboard
 * quando lì non c'è ancora un riquadro attivo.
 */
function useReleaseKeyboard(overlayShown: boolean, dashboard: boolean): void {
  useEffect(() => {
    if (!overlayShown && !(dashboard && currentDashboard().activeKey === null)) return;
    const el = document.activeElement;
    if (el instanceof HTMLElement && el.closest(".xterm")) el.blur();
  }, [overlayShown, dashboard]);
}

/**
 * L'area dei pannelli: le Sessioni del workspace mostrato o, con la dashboard aperta, i terminali di tutti i
 * workspace. Resta sempre montata (i terminali non si smontano mai): le altre viste la coprono senza toccarla.
 */
export default function Workbench() {
  const dashboard = useDashboardShown();
  const scrollRef = useRef<HTMLDivElement>(null);
  useReleaseKeyboard(useOverlayShown(), dashboard);

  return (
    <div className="relative flex min-h-0 min-w-0 flex-1 flex-col">
      {dashboard && <DashboardBar scrollRef={scrollRef} />}
      <TerminalGrid scrollRef={scrollRef} />
    </div>
  );
}
