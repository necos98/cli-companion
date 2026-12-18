import { memo } from "react";
import { focusTerminal, goInbox, openWorkspace } from "../../app/actions/view";
import { useInboxCounts } from "../../hooks/useInbox";
import { useScheduleState } from "../../hooks/useScheduleState";
import { useAllSessions } from "../../hooks/useSessions";
import { useStore } from "../../hooks/useStore";
import { useActivitySignals } from "../../hooks/useWorkspaceActivity";
import { useWorkspaceSearch } from "../../hooks/useWorkspaceSearch";
import { displayStatus, queuedTasks, runningTasks, standbyTasks } from "../../lib/board";
import type { BoardView } from "../../lib/board";
import { globalQueue } from "../../lib/globalQueue";
import { homeLead, nextText, overviewStats, waitingText } from "../../lib/overview";
import { isGlobalQueue } from "../../lib/schedule";
import { statusWord } from "../../lib/status";
import { runningElapsed } from "../../lib/taskPanel";
import type { Workspace } from "../../lib/tauri";
import { cn } from "../../lib/utils";
import { NO_ACTIVITY, workspaceActivity } from "../../lib/workspaceActivity";
import type { ActivitySignal } from "../../lib/workspaceActivity";
import { boardsStore } from "../../stores/boards";
import type { SidebarTerminal } from "../../stores/selectors";
import { visibleWorkspaces, workspacesStore } from "../../stores/workspaces";
import ActivityDot from "../ActivityDot";
import StatusDot from "../StatusDot";
import StatusState from "../StatusState";
import WorkspaceFavicon from "../WorkspaceFavicon";
import WorkspaceSearchBar from "../WorkspaceSearchBar";
import WorkspaceUserLabel from "../WorkspaceUserLabel";
import { usePanelNow } from "../tasks/usePanelNow";
import GlobalQueue from "./GlobalQueue";

const SECTION_TITLE = "mb-2.5 text-[11px] font-medium uppercase tracking-[0.07em] text-faint";

/**
 * Scheda di un workspace: favicon del progetto (o la sua icona, se no le iniziali), nome e pallino di attività
 * con le sue parole (o quante cose aspettano l'utente), task in corso, cosa parte dopo e utente git. Un
 * task al lavoro ha la parola ma non il pallino: accanto a quello del workspace sarebbero due colori per lo
 * stesso stato.
 */
function WorkspaceCard({
  ws,
  board,
  waiting,
  signal,
  now,
}: {
  ws: Workspace;
  board: BoardView | undefined;
  waiting: number;
  signal: ActivitySignal;
  now: number;
}) {
  const running = board ? runningTasks(board) : [];
  const queued = board ? queuedTasks(board) : [];
  const held = board ? standbyTasks(board).length : 0;
  const activity = workspaceActivity(signal, now);
  return (
    <button
      type="button"
      onClick={() => openWorkspace(ws.id, "tasks")}
      className="flex flex-col gap-2.5 rounded-[10px] border bg-base p-3.5 text-left transition-colors hover:border-border-strong focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring"
    >
      <span className="flex items-center gap-2 font-semibold">
        <WorkspaceFavicon workspaceId={ws.id} fallback="initials" name={ws.name} />
        <span className="min-w-0 truncate">{ws.name}</span>
        {activity && <ActivityDot state={activity.state} label={activity.label} />}
        {waiting > 0 ? (
          <span className="ml-auto inline-flex items-center gap-1.5 whitespace-nowrap rounded-full bg-status-attention/15 px-2 py-0.5 text-[11.5px] font-normal text-status-attention">
            <StatusDot tone="wait" />
            {waitingText(waiting)}
          </span>
        ) : (
          activity && (
            // Nascosto agli screen reader: le stesse parole sono già l'etichetta del pallino.
            <span aria-hidden="true" className="ml-auto whitespace-nowrap text-[11px] font-normal text-faint">
              {activity.label}
            </span>
          )
        )}
      </span>
      <span className="flex flex-col gap-1 text-[12.5px] text-text-secondary">
        {running.length > 0 ? (
          running.map((t) => {
            const waits = displayStatus(t) === "question" || displayStatus(t) === "attention";
            return (
              <span key={t.id} className="flex items-center gap-2">
                <span className="min-w-0 flex-1 truncate">
                  #{t.id} {t.title}
                </span>
                {waits ? (
                  <StatusState tone="wait" />
                ) : (
                  <span className="whitespace-nowrap text-[11px] text-status-running">
                    {statusWord("run", runningElapsed(t, now))}
                  </span>
                )}
              </span>
            );
          })
        ) : (
          <span className="text-faint">{board?.paused ? "Coda in pausa" : "Nessun worker al lavoro"}</span>
        )}
      </span>
      <span className="flex items-center gap-3 border-t pt-2 text-xs text-faint">
        <span className="min-w-0 flex-1 truncate">{nextText(queued, held)}</span>
        <WorkspaceUserLabel workspaceId={ws.id} className="max-w-[45%]" />
      </span>
    </button>
  );
}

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
                <td className="max-w-[360px] truncate border-t py-2 pl-2.5 pr-2.5 text-foreground">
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
 * workspace (un clic porta alla sessione). I workspace si cercano per nome, cartella o utente git e si
 * filtrano per attività e per utente.
 * Con la coda globale (App › Orari) anche la coda unica di tutti i workspace, da riordinare qui. Sostituisce
 * la vista Globale.
 */
function HomeView() {
  const workspaces = useStore(workspacesStore, visibleWorkspaces);
  const now = usePanelNow(true);
  const signals = useActivitySignals();
  const { query, setQuery, filters, setFilters, knownUsers, shown, emptyMessage } = useWorkspaceSearch(
    workspaces,
    signals,
    now,
  );
  const boards = useStore(boardsStore, (s) => s.boards);
  const sessions = useAllSessions();
  const counts = useInboxCounts();
  const schedule = useScheduleState();

  const names = new Map(workspaces.map((w) => [w.id, w.name]));
  const workers = sessions.filter((s) => s.worker).length;
  const lead = homeLead(overviewStats(sessions, counts.total));

  return (
    <div className="mx-auto flex max-w-[960px] flex-col gap-7 px-6 pb-10 pt-7">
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
              onSubmit={() => shown[0] && openWorkspace(shown[0].id, "tasks")}
              className="ml-auto w-full max-w-[280px]"
            />
          )}
        </div>
        {workspaces.length === 0 ? (
          <p className="text-[13px] text-faint">Nessun workspace. Aggiungine uno con + nella sidebar.</p>
        ) : shown.length === 0 ? (
          <p className="text-[13px] text-faint">{emptyMessage}</p>
        ) : (
          <div className="grid grid-cols-[repeat(auto-fill,minmax(260px,1fr))] gap-3">
            {shown.map((ws) => (
              <WorkspaceCard
                key={ws.id}
                ws={ws}
                board={boards[ws.id]}
                waiting={counts.byWorkspace[ws.id] ?? 0}
                signal={signals[ws.id] ?? NO_ACTIVITY}
                now={now}
              />
            ))}
          </div>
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
