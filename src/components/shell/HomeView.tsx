import { memo } from "react";
import { focusTerminal, goInbox, openWorkspace } from "../../app/actions/view";
import { useInboxCounts } from "../../hooks/useInbox";
import { useScheduleState } from "../../hooks/useScheduleState";
import { useAllSessions } from "../../hooks/useSessions";
import { useStore } from "../../hooks/useStore";
import { useActivitySignals } from "../../hooks/useWorkspaceActivity";
import { useWorkspaceSearch } from "../../hooks/useWorkspaceSearch";
import { runningTasks } from "../../lib/board";
import { globalQueue } from "../../lib/globalQueue";
import { homeLead, overviewStats } from "../../lib/overview";
import { isGlobalQueue } from "../../lib/schedule";
import { cn } from "../../lib/utils";
import { groupsIn, listedIn, ungroupedIn } from "../../lib/workspaceGroups";
import { boardsStore } from "../../stores/boards";
import type { SidebarTerminal } from "../../stores/selectors";
import { visibleWorkspaces, workspacesStore } from "../../stores/workspaces";
import StatusState from "../StatusState";
import WorkspaceSearchBar from "../WorkspaceSearchBar";
import { usePanelNow } from "../tasks/usePanelNow";
import GlobalQueue from "./GlobalQueue";
import WorkspaceSections from "./WorkspaceSections";

const SECTION_TITLE = "mb-2.5 text-[11px] font-medium uppercase tracking-[0.07em] text-faint";

function SessionsTable({ sessions, names }: { sessions: SidebarTerminal[]; names: Map<string, string> }) {
  if (sessions.length === 0) return <p className="text-[13px] text-faint">Nessuna sessione aperta.</p>;
  return (
    <div className="overflow-x-auto">
      <table className="w-full border-collapse">
        <tbody>
          {sessions.map((s) => {
            return (
              <tr
                key={s.key}
                onClick={() => focusTerminal(s.key)}
                className="cursor-pointer text-[12.5px] text-text-secondary hover:bg-surface"
              >
                {/* Prende lo spazio lasciato dalle altre colonne e si tronca solo quando finisce. */}
                <td className="w-full min-w-[160px] max-w-0 truncate border-t py-2 pl-2.5 pr-2.5 text-foreground">
                  {/* Il titolo è anche il controllo da tastiera della riga. */}
                  <button
                    type="button"
                    onClick={(e) => {
                      e.stopPropagation();
                      focusTerminal(s.key);
                    }}
                    className="max-w-full truncate text-left focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring"
                  >
                    {s.label}
                  </button>
                </td>
                <td className="whitespace-nowrap border-t px-2.5 py-2">{names.get(s.workspaceId) ?? ""}</td>
                <td className="whitespace-nowrap border-t px-2.5 py-2 text-faint">{s.worker ? "worker" : ""}</td>
                <td className="whitespace-nowrap border-t px-2.5 py-2">
                  <StatusState tone={s.tone} />
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>
    </div>
  );
}

/**
 * Home, la vista con cui si apre l'app: in testa una frase ("3 cose aspettano te. 2 agenti al lavoro in 2
 * workspace."), poi i workspace con i task in corso e il prossimo in coda, e le sessioni aperte di tutti i
 * workspace (un clic porta alla sessione). Occupa tutta la larghezza disponibile. I workspace stanno in una
 * sezione per gruppo, poi quelli senza; si cercano per nome, cartella, utente git o gruppo e si filtrano per
 * attività e per utente.
 * Con la coda globale (App › Orari) anche la coda unica di tutti i workspace, da riordinare qui. Sostituisce
 * la vista Globale.
 */
function HomeView() {
  const workspaces = useStore(workspacesStore, visibleWorkspaces);
  const now = usePanelNow(true);
  const signals = useActivitySignals();
  const { query, setQuery, filters, setFilters, knownUsers, blocks, emptyMessage } = useWorkspaceSearch(
    workspaces,
    signals,
    now,
  );
  const groups = groupsIn(blocks);
  const ungrouped = ungroupedIn(blocks);
  // Invio nella ricerca apre la prima scheda: qui i gruppi vengono prima degli altri.
  const first = listedIn(groups)[0] ?? ungrouped[0];
  const boards = useStore(boardsStore, (s) => s.boards);
  const sessions = useAllSessions();
  const counts = useInboxCounts();
  const schedule = useScheduleState();

  const names = new Map(workspaces.map((w) => [w.id, w.name]));
  const workers = sessions.filter((s) => s.worker).length;
  const lead = homeLead(overviewStats(sessions, counts.total));

  return (
    <div className="flex flex-col gap-7 px-6 pb-10 pt-7">
      <div className="flex flex-wrap items-end gap-3">
        <div>
          <h1 className="m-0 text-[22px] font-semibold tracking-tight [text-wrap:balance]">
            <span className={lead.waits ? "text-status-attention" : undefined}>{lead.waiting}</span> {lead.working}
          </h1>
          <p className="mt-1 text-[13px] text-faint">
            {sessions.length - workers === 1 ? "1 sessione aperta" : `${sessions.length - workers} sessioni aperte`} ·{" "}
            {workers === 1 ? "1 worker della coda" : `${workers} worker della coda`}
          </p>
        </div>
        <button
          type="button"
          onClick={() => goInbox(null)}
          className="ml-auto flex h-7 items-center rounded-md border border-border-strong bg-surface px-3 text-[12.5px] transition-colors hover:bg-surface-2 focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring"
        >
          Apri In attesa di te
        </button>
      </div>

      <section>
        <div className="mb-2.5 flex flex-wrap items-center gap-3">
          <h2 className={cn(SECTION_TITLE, "mb-0")}>Workspace</h2>
          {workspaces.length > 0 && (
            <WorkspaceSearchBar
              query={query}
              onQueryChange={setQuery}
              filters={filters}
              onFiltersChange={setFilters}
              knownUsers={knownUsers}
              onSubmit={() => first && openWorkspace(first.id, "tasks")}
              className="ml-auto w-full max-w-[280px]"
            />
          )}
        </div>
        {workspaces.length === 0 ? (
          <p className="text-[13px] text-faint">Nessun workspace. Aggiungine uno con + nella sidebar.</p>
        ) : blocks.length === 0 ? (
          <p className="text-[13px] text-faint">{emptyMessage}</p>
        ) : (
          <WorkspaceSections
            groups={groups}
            ungrouped={ungrouped}
            boards={boards}
            waiting={counts.byWorkspace}
            signals={signals}
            now={now}
          />
        )}
      </section>

      {schedule && isGlobalQueue(schedule.schedule) && (
        <GlobalQueue
          entries={globalQueue(workspaces, boards)}
          running={workspaces.reduce((n, ws) => {
            const board = boards[ws.id];
            return n + (board ? runningTasks(board).length : 0);
          }, 0)}
          limit={schedule.schedule.global_max_parallel}
        />
      )}

      <section>
        <h2 className={SECTION_TITLE}>Sessioni attive</h2>
        <SessionsTable sessions={sessions} names={names} />
      </section>
    </div>
  );
}

export default memo(HomeView);
