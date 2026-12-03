import { useRef } from "react";
import type { KeyboardEvent } from "react";
import { nextTabIndex } from "../../lib/taskPanelView";
import { cn } from "@/lib/utils";

export interface PanelTabItem {
  id: string;
  label: string;
  /** Numero arancione accanto all'etichetta; assente o 0 = nessun badge. */
  badge?: number;
  /** Testo letto dagli screen reader per il badge (es. "3 elementi ti aspettano"). */
  badgeLabel?: string;
}

interface PanelTabsProps {
  ariaLabel: string;
  /** Prefisso degli id (lo stesso che il chiamante usa per i tabpanel con `panelTabIds`). */
  idPrefix: string;
  tabs: readonly PanelTabItem[];
  activeId: string;
  onSelect: (id: string) => void;
}

/** Id del pannello controllato dalla tab `id`, per `aria-controls` / `aria-labelledby`. */
export function panelTabIds(prefix: string, id: string) {
  return { tab: `${prefix}-tab-${id}`, panel: `${prefix}-panel-${id}` };
}

/** Barra di tab (`role=tablist`): frecce sinistra/destra, Home e End spostano e attivano la tab. */
export default function PanelTabs({ ariaLabel, idPrefix, tabs, activeId, onSelect }: PanelTabsProps) {
  const refs = useRef(new Map<string, HTMLButtonElement>());

  const onKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    const current = tabs.findIndex((t) => t.id === activeId);
    const next = nextTabIndex(tabs.length, current, e.key);
    if (next === null) return;
    e.preventDefault();
    const target = tabs[next];
    onSelect(target.id);
    refs.current.get(target.id)?.focus();
  };

  return (
    <div
      role="tablist"
      aria-label={ariaLabel}
      onKeyDown={onKeyDown}
      className="flex h-full min-w-0 flex-1 items-stretch"
    >
      {tabs.map((tab) => {
        const active = tab.id === activeId;
        const ids = panelTabIds(idPrefix, tab.id);
        return (
          <button
            key={tab.id}
            ref={(el) => {
              if (el) refs.current.set(tab.id, el);
              else refs.current.delete(tab.id);
            }}
            type="button"
            role="tab"
            id={ids.tab}
            aria-selected={active}
            aria-controls={ids.panel}
            tabIndex={active ? 0 : -1}
            onClick={() => onSelect(tab.id)}
            className={cn(
              "relative flex items-center gap-1.5 px-2 text-[13px] transition-colors focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-inset focus-visible:ring-ring",
              active ? "font-semibold text-foreground" : "text-muted-foreground hover:text-foreground",
            )}
          >
            {tab.label}
            {tab.badge ? (
              <span
                aria-label={tab.badgeLabel}
                className="rounded-full bg-status-attention px-1.5 font-mono text-[10px] leading-4 text-primary-foreground"
              >
                {tab.badge}
              </span>
            ) : null}
            {active && <span aria-hidden="true" className="absolute inset-x-2 bottom-0 h-0.5 rounded bg-primary" />}
          </button>
        );
      })}
    </div>
  );
}
