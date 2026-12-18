import { memo } from "react";
import type { RefObject } from "react";
import { ChevronDown, ChevronUp, Minimize2 } from "lucide-react";
import { toggleMaximizePane } from "../../app/actions/panes";
import { useDashboardView } from "../../hooks/useDashboard";

/** Quanta parte dell'area scorre ogni pulsante: resta in vista un po' di ciò che c'era. */
const PAGE_STEP = 0.9;

const BUTTON =
  "inline-flex h-6 flex-shrink-0 items-center gap-1.5 whitespace-nowrap rounded-md border border-border-strong bg-surface px-1 text-text-secondary transition-colors hover:bg-surface-2 hover:text-foreground focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring [&_svg]:size-4";

const SCROLL_BUTTONS = [
  { direction: -1, title: "Scorri in su", label: "Scorri la pagina in su", icon: ChevronUp },
  { direction: 1, title: "Scorri in giù", label: "Scorri la pagina in giù", icon: ChevronDown },
] as const;

const counted = (n: number, one: string, many: string): string => `${n} ${n === 1 ? one : many}`;

/**
 * Riga sopra la dashboard dei terminali: quanti sono e in quanti progetti, come scorrere la pagina quando non ci stanno
 * tutti (la rotella sopra un terminale scorre il terminale) e il ritorno alla griglia da un riquadro ingrandito.
 */
function DashboardBar({ scrollRef }: { scrollRef: RefObject<HTMLDivElement> }) {
  const { terminals, height, maximizedKey } = useDashboardView();
  const projects = new Set(terminals.map((t) => t.workspaceId)).size;

  const scrollPage = (direction: 1 | -1) => {
    const el = scrollRef.current;
    if (!el) return;
    const still = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    el.scrollBy({ top: direction * el.clientHeight * PAGE_STEP, behavior: still ? "auto" : "smooth" });
  };

  return (
    <header className="flex h-[34px] flex-shrink-0 items-center gap-3 border-b px-4 text-xs text-faint">
      <h1 className="m-0 whitespace-nowrap text-[13px] font-semibold text-foreground">Terminali</h1>
      {terminals.length > 0 && (
        <span className="whitespace-nowrap">
          {counted(terminals.length, "attivo", "attivi")} in {counted(projects, "progetto", "progetti")}
        </span>
      )}
      <div className="ml-auto flex min-w-0 items-center gap-1.5">
        {maximizedKey !== null && (
          <button type="button" onClick={() => toggleMaximizePane(maximizedKey)} className={`${BUTTON} px-2`}>
            <Minimize2 aria-hidden="true" />
            Torna alla griglia
          </button>
        )}
        {height !== null && (
          <>
            <span className="truncate" title="Ctrl+Maiusc+PagGiù e Ctrl+Maiusc+PagSu passano al terminale dopo o prima">
              La rotella sulle intestazioni scorre la pagina
            </span>
            {SCROLL_BUTTONS.map(({ direction, title, label, icon: Icon }) => (
              <button
                key={direction}
                type="button"
                onClick={() => scrollPage(direction)}
                title={title}
                aria-label={label}
                className={BUTTON}
              >
                <Icon aria-hidden="true" />
              </button>
            ))}
          </>
        )}
      </div>
    </header>
  );
}

export default memo(DashboardBar);
