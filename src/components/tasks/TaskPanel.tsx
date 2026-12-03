import { useCallback, useId, useMemo, useState } from "react";
import type { KeyboardEvent } from "react";
import { AlertTriangle, ListOrdered, Loader2, MessageCircleQuestion, Sparkles, XCircle } from "lucide-react";
import { useTaskAgents } from "../../hooks/useTaskAgents";
import { api } from "../../lib/tauri";
import type { Workspace } from "../../lib/tauri";
import type { BotImage } from "../../lib/bots";
import { runningTasks, taskCounts } from "../../lib/board";
import type { BoardView, TaskAction } from "../../lib/board";
import { needsYou } from "../../lib/needsYou";
import { PANEL_WIDTH_CSS, TASK_TAB_ID } from "../../lib/taskPanelView";
import type { PanelWidthMode } from "../../lib/taskPanelView";
import { EXTRA_PANEL_TABS } from "./panelTabRegistry";
import { panelTabIds } from "./PanelTabs";
import type { PanelTabItem } from "./PanelTabs";
import PanelRail from "./PanelRail";
import type { PanelRailItem } from "./PanelRail";
import TaskPanelHeader from "./TaskPanelHeader";
import TaskTab from "./TaskTab";
import { usePanelNow } from "./usePanelNow";
import { useTaskPanelView } from "./useTaskPanelView";

/**
 * Props del pannello Task di un workspace (accanto alla griglia dei terminali).
 *
 * Il pannello chiama direttamente `api` (src/lib/tauri.ts) per le azioni
 * (accetta/scarta proposte, riprova, pausa, riordina…) e passa a `onBoard` la
 * `BoardView` restituita: App la fonde nello stato (`mergeBoard` per `rev`).
 * Gli eventi `board-update` arrivano comunque da soli.
 */
export interface TaskPanelProps {
  workspace: Workspace;
  /** Coda corrente; null finché `board_get` non ha risposto (o è fallito). */
  board: BoardView | null;
  /** Errore del caricamento iniziale della board, se c'è. */
  loadError?: string | null;
  /** Compresso (barra di 48 px con i soli contatori) o espanso (stretto o largo, vedi `useTaskPanelView`). Ricordato da App per workspace. */
  collapsed: boolean;
  onToggleCollapsed: () => void;
  /** Aggiorna la board in App con la risposta di un comando. */
  onBoard: (board: BoardView) => void;
  /** Apre il Tasks Manager del workspace, col dettaglio di `taskId` se dato. */
  onOpenManager: (taskId?: string) => void;
  /** Apre un nuovo tab Task Intake nel workspace. */
  onOpenIntake: () => void;
  /** Apre il Tasks Manager con il dialog "Nuovo task". */
  onNewTask: () => void;
  /** Mette a fuoco un tab nella griglia dei terminali (es. il worker di un task in corso). */
  onFocusTab: (tabId: string) => void;
  /** Nome del bot di un tab (se la funzione e' attiva). */
  botOf?: (tabId: string) => string | undefined;
  /** Immagine del bot di un tab (se il suo nome ne ha una). */
  botImageOf?: (tabId: string) => BotImage | undefined;
}

/** Larghezza di partenza di una tab: quella dichiarata dalla tab registrata (la tab Task e' stretta). */
function defaultWidthOf(tabId: string): PanelWidthMode {
  return EXTRA_PANEL_TABS.find((t) => t.id === tabId)?.defaultWidth ?? "narrow";
}

const TAB_IDS = [TASK_TAB_ID, ...EXTRA_PANEL_TABS.map((t) => t.id)];

/** Pannello del workspace a tab: Task (serve a te, in corso, in coda trascinabile, fatti) e le tab registrate. */
export default function TaskPanel({
  workspace,
  board,
  loadError,
  collapsed,
  onToggleCollapsed,
  onBoard,
  onOpenManager,
  onOpenIntake,
  onNewTask,
  onFocusTab,
  botOf,
  botImageOf,
}: TaskPanelProps) {
  const workspaceId = workspace.id;
  const [error, setError] = useState<string | null>(null);
  const [pausing, setPausing] = useState(false);
  const agents = useTaskAgents(workspace);
  const view = useTaskPanelView(workspaceId, TAB_IDS, defaultWidthOf);
  const idPrefix = useId();

  const counts = useMemo(() => taskCounts(board), [board]);
  const running = useMemo(() => (board ? runningTasks(board) : []), [board]);
  const needsYouItems = useMemo(() => (board ? needsYou(board) : []), [board]);
  const now = usePanelNow(!collapsed && running.length > 0);

  /** Esegue un comando sulla board: la risposta va ad App, un errore resta in linea. */
  const run = useCallback(
    async (command: () => Promise<BoardView>) => {
      setError(null);
      try {
        onBoard(await command());
      } catch (e) {
        setError(String(e));
      }
    },
    [onBoard],
  );

  const togglePause = async () => {
    if (!board) return;
    setPausing(true);
    await run(() => api.boardSet(workspaceId, { paused: !board.paused }));
    setPausing(false);
  };
  const retry = useCallback(
    (taskId: string) => run(() => api.taskAction(workspaceId, taskId, "retry")),
    [run, workspaceId],
  );
  const move = useCallback(
    (taskId: string, beforeId: string | null) => {
      void run(() => api.taskMove(workspaceId, taskId, beforeId ?? undefined));
    },
    [run, workspaceId],
  );
  const taskAction = useCallback(
    (taskId: string, action: TaskAction) => {
      void run(() => api.taskAction(workspaceId, taskId, action));
    },
    [run, workspaceId],
  );

  const tabs = useMemo<PanelTabItem[]>(
    () => [
      {
        id: TASK_TAB_ID,
        label: "Task",
        badge: needsYouItems.length,
        badgeLabel: `${needsYouItems.length} in attesa di te`,
      },
      ...EXTRA_PANEL_TABS.map((t) => ({ id: t.id, label: t.label })),
    ],
    [needsYouItems.length],
  );

  if (collapsed) {
    const items: PanelRailItem[] = [
      {
        key: "proposals",
        icon: Sparkles,
        count: counts.proposals,
        label: "proposte in attesa",
        className: "text-primary",
      },
      {
        key: "running",
        icon: Loader2,
        count: counts.running - counts.attention - counts.question,
        label: "task in corso",
        className: "text-status-running",
      },
      {
        key: "attention",
        icon: AlertTriangle,
        count: counts.attention,
        label: "task richiedono attenzione",
        className: "text-status-attention",
      },
      {
        key: "question",
        icon: MessageCircleQuestion,
        count: counts.question,
        label: "task in attesa di risposta",
        className: "text-primary",
      },
      {
        key: "queued",
        icon: ListOrdered,
        count: counts.queued,
        label: "task in coda",
        className: "text-muted-foreground",
      },
      { key: "failed", icon: XCircle, count: counts.failed, label: "task falliti", className: "text-destructive" },
    ];
    return (
      <PanelRail
        ariaLabel="Task del workspace, compresso"
        items={items.filter((i) => i.count > 0 || i.key === "queued" || i.key === "running")}
        onExpand={onToggleCollapsed}
      />
    );
  }

  // Esc riporta il pannello largo alla larghezza stretta (non tocca i terminali: sono fuori dal pannello).
  const onKeyDown = (e: KeyboardEvent<HTMLElement>) => {
    if (e.key !== "Escape" || view.width !== "wide" || e.defaultPrevented) return;
    e.preventDefault();
    view.setWidth("narrow");
  };

  const extraTab = EXTRA_PANEL_TABS.find((t) => t.id === view.tab);
  const ids = panelTabIds(idPrefix, view.tab);

  return (
    <aside
      aria-label="Task del workspace"
      onKeyDown={onKeyDown}
      style={{ width: PANEL_WIDTH_CSS[view.width] }}
      className="flex min-h-0 flex-shrink-0 flex-col overflow-hidden rounded-[10px] border bg-base"
    >
      <TaskPanelHeader
        tabs={tabs}
        activeTab={view.tab}
        idPrefix={idPrefix}
        onSelectTab={view.selectTab}
        width={view.width}
        onToggleWidth={view.toggleWidth}
        paused={board ? board.paused : null}
        pausing={pausing}
        onTogglePause={() => void togglePause()}
        onOpenManager={() => onOpenManager()}
        onCollapse={onToggleCollapsed}
      />

      {error && (
        <p role="alert" className="flex-shrink-0 break-words border-b px-2.5 py-2 text-[11px] text-destructive">
          {error}
        </p>
      )}

      <div role="tabpanel" id={ids.panel} aria-labelledby={ids.tab} className="flex min-h-0 flex-1 flex-col">
        {extraTab ? (
          extraTab.render({
            workspace,
            wide: view.width === "wide",
            setWidth: view.setWidth,
            onOpenManager,
            onFocusTab,
          })
        ) : (
          <TaskTab
            workspaceId={workspaceId}
            board={board}
            loadError={loadError}
            needsYouItems={needsYouItems}
            agents={agents}
            now={now}
            onBoard={onBoard}
            onRetry={retry}
            onMove={move}
            onTaskAction={taskAction}
            onOpenManager={onOpenManager}
            onOpenIntake={onOpenIntake}
            onNewTask={onNewTask}
            onFocusTab={onFocusTab}
            botOf={botOf}
            botImageOf={botImageOf}
          />
        )}
      </div>
    </aside>
  );
}
