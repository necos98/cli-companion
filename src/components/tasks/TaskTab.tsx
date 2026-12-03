import { useMemo, useRef } from "react";
import { Plus, Sparkles } from "lucide-react";
import { isParallel, queuedTasks, runningTasks, taskCounts } from "../../lib/board";
import type { BoardView, TaskAction } from "../../lib/board";
import type { BotImage } from "../../lib/bots";
import type { NeedsYouItem } from "../../lib/needsYou";
import { agentBadge } from "../../lib/taskAgent";
import type { TaskAgents } from "../../lib/taskAgent";
import { recentDone, taskSummary } from "../../lib/taskSummary";
import NeedsYouSection from "./NeedsYouSection";
import PanelQueue from "./PanelQueue";
import PanelRecent from "./PanelRecent";
import PanelRunningCard from "./PanelRunningCard";
import PanelSection from "./PanelSection";
import type { PanelSectionKey } from "./PanelSection";
import TaskSummaryBar from "./TaskSummaryBar";

interface TaskTabProps {
  workspaceId: string;
  /** Coda corrente; null finche' `board_get` non ha risposto (o e' fallito). */
  board: BoardView | null;
  loadError?: string | null;
  /** Voci "Serve a te" gia' calcolate dal pannello (servono anche al badge della tab). */
  needsYouItems: readonly NeedsYouItem[];
  agents: TaskAgents;
  /** Istante corrente per i tempi trascorsi. */
  now: number;
  onBoard: (board: BoardView) => void;
  onRetry: (taskId: string) => Promise<void>;
  onMove: (taskId: string, beforeId: string | null) => void;
  onTaskAction: (taskId: string, action: TaskAction) => void;
  onOpenManager: (taskId?: string) => void;
  onOpenIntake: () => void;
  onNewTask: () => void;
  onFocusTab: (tabId: string) => void;
  botOf?: (tabId: string) => string | undefined;
  botImageOf?: (tabId: string) => BotImage | undefined;
}

const FOOTER_BUTTON =
  "flex h-8 flex-1 items-center justify-center gap-1.5 rounded-md border border-border-strong text-[13px] transition-colors hover:bg-surface-2 focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring";

const NOTICE = "mx-2.5 mt-2.5 rounded-lg bg-status-running/10 px-2.5 py-2 text-xs text-status-running";

/** Corpo della tab Task: riepilogo, serve a te, in corso, in coda trascinabile, fatti di recente e piede con "Nuovo task". */
export default function TaskTab({
  workspaceId,
  board,
  loadError,
  needsYouItems,
  agents,
  now,
  onBoard,
  onRetry,
  onMove,
  onTaskAction,
  onOpenManager,
  onOpenIntake,
  onNewTask,
  onFocusTab,
  botOf,
  botImageOf,
}: TaskTabProps) {
  const scrollRef = useRef<HTMLDivElement>(null);
  const counts = useMemo(() => taskCounts(board), [board]);
  const running = useMemo(() => (board ? runningTasks(board) : []), [board]);
  const queued = useMemo(() => (board ? queuedTasks(board) : []), [board]);
  const summary = useMemo(() => (board ? taskSummary(board, now) : null), [board, now]);
  const recent = useMemo(() => (board ? recentDone(board, now) : null), [board, now]);

  const available = useMemo(() => {
    const keys = new Set<PanelSectionKey>();
    if (running.length > 0) keys.add("running");
    if (queued.length > 0) keys.add("queue");
    if (counts.proposals > 0) keys.add("proposals");
    if (recent && recent.items.length > 0) keys.add("recent");
    return keys;
  }, [running, queued, counts.proposals, recent]);

  const jumpTo = (section: PanelSectionKey) => {
    const reduceMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    scrollRef.current
      ?.querySelector(`[data-section="${section}"]`)
      ?.scrollIntoView({ block: "start", behavior: reduceMotion ? "auto" : "smooth" });
  };

  const parallel = board ? isParallel(board.delivery ?? { mode: "commit", parallel: false }) : false;
  const hasActive = running.length + queued.length + counts.failed + counts.proposals > 0;

  return (
    <>
      {board?.paused && <div className={NOTICE}>Coda in pausa: i task in corso finiscono, nessuno nuovo parte.</div>}
      {board?.schedule_blocked && (
        <div className={NOTICE}>Fuori fascia oraria: nessun task parte finché la fascia non si apre.</div>
      )}

      <div ref={scrollRef} className="flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto overflow-x-hidden p-2.5">
        {!board ? (
          <p className="px-1 text-xs text-muted-foreground" role={loadError ? "alert" : "status"}>
            {loadError ? <span className="break-words text-destructive">{loadError}</span> : "Caricamento…"}
          </p>
        ) : (
          <>
            {summary && counts.total + counts.proposals > 0 && (
              <TaskSummaryBar summary={summary} available={available} onJump={jumpTo} />
            )}

            <NeedsYouSection
              workspaceId={workspaceId}
              board={board}
              items={needsYouItems}
              agents={agents}
              onBoard={onBoard}
              onRetry={onRetry}
              onOpenManager={onOpenManager}
              onFocusTab={onFocusTab}
              botOf={botOf}
              botImageOf={botImageOf}
            />

            {running.length > 0 && (
              <PanelSection
                title="IN CORSO"
                sectionKey="running"
                count={parallel ? `${running.length}/${board.max_parallel}` : running.length}
              >
                {running.map((t) => (
                  <PanelRunningCard
                    key={t.id}
                    task={t}
                    now={now}
                    bots={agents.bots}
                    agent={agentBadge(agents, t.agent)}
                    bot={t.session ? botOf?.(t.session) : undefined}
                    botImage={t.session ? botImageOf?.(t.session) : undefined}
                    onClick={() => (t.session ? onFocusTab(t.session) : onOpenManager(t.id))}
                  />
                ))}
              </PanelSection>
            )}

            {queued.length > 0 && (
              <PanelSection
                title="IN CODA"
                sectionKey="queue"
                count={queued.length}
                hint={queued.length > 1 ? "trascina per riordinare" : undefined}
              >
                <PanelQueue
                  queue={queued}
                  allTasks={board.tasks}
                  bots={agents.bots}
                  onOpen={onOpenManager}
                  onMove={onMove}
                  onAction={onTaskAction}
                />
              </PanelSection>
            )}

            {recent && recent.items.length > 0 && (
              <PanelRecent recent={recent} mode={board.delivery?.mode} onOpen={onOpenManager} />
            )}

            {!hasActive && (
              <div className="flex flex-col items-center gap-2 px-2 py-6 text-center">
                <p className="text-[13px] font-medium">{counts.total === 0 ? "Nessun task" : "Nessun task attivo"}</p>
                {counts.total > 0 && (
                  <p className="text-xs text-muted-foreground">
                    {counts.done === 1 ? "1 task fatto" : `${counts.done} task fatti`}
                  </p>
                )}
                {counts.total === 0 && (
                  <button
                    type="button"
                    onClick={onOpenIntake}
                    className="mt-1 flex h-8 items-center gap-1.5 rounded-md border border-border-strong bg-surface px-3 text-[13px] transition-colors hover:bg-surface-2 focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring"
                  >
                    <Sparkles className="h-3.5 w-3.5 text-primary" aria-hidden="true" />
                    Apri Task Intake
                  </button>
                )}
              </div>
            )}
          </>
        )}
      </div>

      <footer className="flex flex-shrink-0 gap-1.5 border-t p-2.5">
        <button type="button" onClick={onNewTask} className={`${FOOTER_BUTTON} text-text-secondary`}>
          <Plus className="h-3.5 w-3.5" aria-hidden="true" />
          Nuovo task
        </button>
        <button type="button" onClick={onOpenIntake} className={`${FOOTER_BUTTON} bg-surface`}>
          <Sparkles className="h-3.5 w-3.5 text-primary" aria-hidden="true" />
          Task Intake
        </button>
      </footer>
    </>
  );
}
