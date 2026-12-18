import { Fragment, memo } from "react";
import { openWorkspace } from "../../app/actions/view";
import { useAllSessions } from "../../hooks/useSessions";
import { useStore } from "../../hooks/useStore";
import { breadcrumbs } from "../../lib/crumbs";
import type { CrumbTarget } from "../../lib/crumbs";
import type { Workspace } from "../../lib/tauri";
import { navStore } from "../../stores/nav";
import type { NavView } from "../../stores/nav";
import { queueStore } from "../../stores/queue";
import NowBar from "./NowBar";

/** Risale a un livello del percorso. */
function goTo(target: CrumbTarget, workspaceId: string): void {
  if (target === "tasks") queueStore.setView("queue");
  if (target === "code") navStore.setCodeTab("git");
  openWorkspace(workspaceId, target);
}

/**
 * Riga in cima all'area principale: a sinistra dove ci si trova (Home, In attesa di te, Terminali o
 * workspace › sezione › titolo della sessione, con i pezzi cliccabili per risalire), a destra cosa sta
 * succedendo adesso.
 */
function TopLine({ view, ws }: { view: NavView; ws: Workspace | undefined }) {
  const section = useStore(navStore, (s) => s.section);
  const codeTab = useStore(navStore, (s) => s.codeTab);
  const tasksView = useStore(queueStore, (s) => s.view);
  const sessions = useAllSessions();
  const sessionTitle = (ws && sessions.find((s) => s.workspaceId === ws.id && s.active)?.label) || null;
  const crumbs = breadcrumbs({ view, workspaceName: ws?.name ?? null, section, tasksView, codeTab, sessionTitle });

  return (
    <div className="flex min-h-[34px] flex-shrink-0 flex-wrap items-center gap-x-4 gap-y-0.5 border-b bg-base py-1 pl-4 pr-3 text-xs">
      <nav aria-label="Dove ti trovi" className="flex min-w-0 flex-[1_1_220px] items-center gap-0.5 whitespace-nowrap">
        {crumbs.map(({ label, target }, i) => (
          <Fragment key={`${i}:${label}`}>
            {i > 0 && (
              <span aria-hidden="true" className="flex-none text-border-strong">
                ›
              </span>
            )}
            {target === null || !ws ? (
              <span
                aria-current="page"
                title={label}
                className="min-w-0 truncate rounded px-[5px] py-0.5 font-medium text-foreground"
              >
                {label}
              </span>
            ) : (
              <button
                type="button"
                onClick={() => goTo(target, ws.id)}
                className="flex-none rounded px-[5px] py-0.5 text-faint transition-colors hover:bg-surface hover:text-foreground focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring"
              >
                {label}
              </button>
            )}
          </Fragment>
        ))}
      </nav>
      <NowBar ws={ws} />
    </div>
  );
}

export default memo(TopLine);
