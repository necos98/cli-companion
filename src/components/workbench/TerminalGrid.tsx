import { memo, useLayoutEffect } from "react";
import type { FocusEvent, RefObject } from "react";
import { activatePane } from "../../app/actions/panes";
import { useDashboardShown, useDashboardView } from "../../hooks/useDashboard";
import { useStore } from "../../hooks/useStore";
import { useOverlayShown } from "../../hooks/useView";
import { shallowEqual } from "../../lib/store";
import { cn } from "../../lib/utils";
import { layoutStore, shownPaneLayouts } from "../../stores/layout";
import { tabsStore } from "../../stores/tabs";
import DashboardEmpty from "./DashboardEmpty";
import GridDividers from "./GridDividers";
import Logo from "../Logo";
import TerminalPane from "./TerminalPane";
import { useDashboardScroll } from "./useDashboardScroll";
import { useDashboardViewport } from "./useDashboardViewport";
import { useInertRef } from "./useInertRef";
import { useWheelGuard } from "./useWheelGuard";

const tabKeys = (tabs: ReturnType<typeof tabsStore.getState>) => tabs.map((t) => t.key);

const anyPaneVisible = (s: ReturnType<typeof layoutStore.getState>) =>
  Object.values(shownPaneLayouts(s)).some((p) => p.visible);

/**
 * Nella dashboard la tastiera può arrivare a un terminale, o alla sua chat, anche senza un clic (Tab, o il fuoco restituito da un
 * dialogo chiuso): quel riquadro diventa l'attivo, così il bordo dice sempre chi riceve i tasti.
 */
function followKeyboard(e: FocusEvent<HTMLElement>): void {
  if (!e.target.closest("[data-terminal-host], [data-chat-root]")) return;
  const key = e.target.closest<HTMLElement>("[data-pane]")?.dataset.pane;
  if (key) activatePane(key);
}

/**
 * Area dei pannelli. TUTTI i TerminalView di TUTTI i gruppi sono figli
 * diretti di questo contenitore, con chiave stabile e nell'ordine di
 * creazione: layout, riordino, cambio gruppo, maximize e dashboard cambiano
 * solo lo stile (rettangolo / display), mai la struttura del DOM, quindi
 * nessun terminale viene smontato o spostato (ucciderebbe il pty).
 * Il contenitore interno e' fisso (inset 3px + 3px per pannello =
 * 6px di margine e di spazio fra i pannelli); nella dashboard, con molti
 * terminali, e' piu' alto dell'area e quello esterno (`scrollRef`) scorre.
 *
 * Si iscrive alle sole chiavi dei tab: ogni pannello legge da sé il resto.
 */
function TerminalGrid({ scrollRef }: { scrollRef: RefObject<HTMLDivElement> }) {
  const keys = useStore(tabsStore, tabKeys, shallowEqual);
  const visible = useStore(layoutStore, anyPaneVisible);
  const dashboard = useDashboardShown();
  const { terminals, height } = useDashboardView();
  const overlayShown = useOverlayShown();
  const inertRef = useInertRef(overlayShown);
  useDashboardViewport(scrollRef, dashboard);
  useDashboardScroll(scrollRef, dashboard);
  useWheelGuard(scrollRef, dashboard);

  // Le altre viste non scorrono: la griglia del workspace parte sempre dall'alto.
  useLayoutEffect(() => {
    if (!dashboard) scrollRef.current?.scrollTo(0, 0);
  }, [dashboard, scrollRef]);

  return (
    <div
      ref={scrollRef}
      onFocus={dashboard ? followKeyboard : undefined}
      className={cn(
        "relative min-h-0 min-w-0 flex-1 bg-pane-area",
        dashboard && "overflow-y-auto overflow-x-hidden overscroll-contain",
      )}
    >
      <div
        className="absolute inset-[3px]"
        style={dashboard && height !== null ? { bottom: "auto", height } : undefined}
        aria-hidden={overlayShown || undefined}
        // `inert` solo come attributo (niente remount): i terminali
        // coperti da un'altra vista non restano raggiungibili con Tab.
        ref={inertRef}
      >
        {dashboard && terminals.length === 0 && <DashboardEmpty />}
        {!dashboard && !visible && (
          <div className="absolute inset-[3px] flex flex-col items-center justify-center gap-3 rounded-[10px] border bg-pane-area p-5">
            <Logo size={40} />
            <span className="text-[13px] font-medium">Nessuna sessione aperta</span>
            <span className="text-center text-xs text-muted-foreground">
              Avvia un agente o una shell con «Nuova sessione», in alto a destra.
            </span>
          </div>
        )}
        {keys.map((key) => (
          <TerminalPane key={key} tabId={key} />
        ))}
        <GridDividers hidden={dashboard} />
      </div>
    </div>
  );
}

export default memo(TerminalGrid);
