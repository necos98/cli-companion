import { useCallback, useEffect, useMemo, useState } from "react";
import KanbanView from "./KanbanView";
import NewTaskDialog from "./NewTaskDialog";
import PlanView from "./PlanView";
import QueueBar from "./QueueBar";
import QueueView from "./QueueView";
import TaskDetail from "./TaskDetail";
import { useCommand } from "./useDetailCommand";
import { useManagerSelection } from "./useManagerSelection";
import { usePanelNow } from "./usePanelNow";
import { useWorkspaceRepos } from "./useWorkspaceRepos";
import { GoalLinksContext } from "../project/goalLinks";
import type { GoalFocus } from "../project/ProjectRoadmap";
import { useProjectOf } from "../../hooks/useProject";
import { useStore } from "../../hooks/useStore";
import { useTaskAgents } from "../../hooks/useTaskAgents";
import { clampToBounds } from "../../lib/board";
import type { BoardView, Task } from "../../lib/board";
import { goalTitle } from "../../lib/project";
import { repoOptions } from "../../lib/taskForm";
import { NO_FILTER, applyFilter, planEnabled, validFilter } from "../../lib/taskQueue";
import type { QueueFilter } from "../../lib/taskQueue";
import type { TasksManagerIntent } from "../../lib/taskViews";
import { api } from "../../lib/tauri";
import type { Workspace } from "../../lib/tauri";
import { queueStore } from "../../stores/queue";

interface Props {
  workspace: Workspace;
  /** Coda corrente; null finché `board_get` non ha risposto. */
  board: BoardView | null;
  /** Errore del caricamento iniziale (`board_get` fallito). */
  loadError: string | null;
  /** Aggiorna la coda nell'archivio con la risposta di un comando. */
  onBoard: (board: BoardView) => void;
  /** Porta alla sessione del worker di un task. */
  onOpenSession: (tabId: string) => void;
  /** Apre una sessione Task Intake nel workspace. */
  onOpenIntake: () => void;
  /** Apre una sessione Project Manager nel workspace (stato vuoto del Piano). */
  onOpenProjectManager: () => void;
  /** Richiesta di apertura da fuori (dettaglio di un task, "Nuovo task"). */
  intent: TasksManagerIntent | null;
  /** La sessione del worker esiste ancora? Serve a "Apri la sessione" di un task Fallito. */
  isTabOpen: (tabId: string) => boolean;
}

/**
 * Sezione Task di un workspace: barra della coda (stato, pausa, worker, viste, filtri), le tre viste Coda,
 * Bacheca e Piano, il dettaglio del task a destra e il dialogo "Nuovo task". Montata con `key = workspace.id`:
 * selezione e filtri nascono a ogni cambio di workspace.
 */
export default function TasksPage({
  workspace,
  board,
  loadError,
  onBoard,
  onOpenSession,
  onOpenIntake,
  onOpenProjectManager,
  intent,
  isTabOpen,
}: Props) {
  const view = useStore(queueStore, (s) => s.view);
  const now = usePanelNow(true);
  const header = useCommand(onBoard);
  const agents = useTaskAgents(workspace);
  const detected = useWorkspaceRepos(workspace.id);
  const { view: project } = useProjectOf(workspace.id);
  const [newTaskOpen, setNewTaskOpen] = useState(intent?.newTask === true);
  const [filter, setFilter] = useState<QueueFilter>(NO_FILTER);
  const [focusGoal, setFocusGoal] = useState<GoalFocus | null>(() =>
    intent?.roadmap ? { ...intent.roadmap, nonce: intent.nonce } : null,
  );
  const { taskId: selectedId, selectTask, clear } = useManagerSelection(board, intent, intent?.nonce);

  const tasks = board?.tasks;
  const repoChoices = useMemo(() => repoOptions(tasks ?? [], detected), [tasks, detected]);
  const activeFilter = useMemo(() => validFilter(filter, tasks ?? []), [filter, tasks]);
  const visible = useMemo(() => applyFilter(tasks ?? [], activeFilter), [tasks, activeFilter]);
  const selected = tasks?.find((t) => t.id === selectedId) ?? null;
  const plan = planEnabled(workspace);

  // Richieste da fuori anche a sezione già aperta.
  useEffect(() => {
    if (intent?.newTask) setNewTaskOpen(true);
    if (intent?.roadmap) setFocusGoal({ ...intent.roadmap, nonce: intent.nonce });
  }, [intent?.nonce]); // eslint-disable-line react-hooks/exhaustive-deps

  const onCreated = useCallback(
    (task: Task | null) => {
      if (task) selectTask(task.id);
    },
    [selectTask],
  );
  const openNewTask = useCallback(() => setNewTaskOpen(true), []);
  const showBoard = useCallback(() => queueStore.setView("board"), []);
  const clearFocusGoal = useCallback(() => setFocusGoal(null), []);

  // I chip dei task portano al Piano, dove l'obiettivo si evidenzia. Senza Piano acceso non c'è contesto: nessun chip.
  const goalLinks = useMemo(
    () =>
      plan
        ? {
            titleOf: (id: string) => goalTitle(project, id),
            open: (id: string) => {
              queueStore.setView("plan");
              setFocusGoal((prev) => ({ id, nonce: (prev?.nonce ?? 0) + 1 }));
            },
          }
        : null,
    [plan, project],
  );

  let body;
  if (!board) {
    body = (
      <div className="flex h-full items-center justify-center p-6">
        <p className="text-[13px] text-muted-foreground">{loadError ? "Coda non disponibile." : "Caricamento…"}</p>
      </div>
    );
  } else if (view === "plan") {
    body = (
      <PlanView
        workspace={workspace}
        tasks={board.tasks}
        now={now}
        focusGoal={focusGoal}
        onGoalFocused={clearFocusGoal}
        onSelectTask={selectTask}
        onOpenProjectManager={onOpenProjectManager}
      />
    );
  } else if (view === "board") {
    body = (
      <KanbanView
        workspaceId={workspace.id}
        board={board}
        agents={agents}
        visible={visible}
        filter={activeFilter}
        selectedId={selectedId}
        onSelect={selectTask}
        onBoard={onBoard}
        showRepo={repoChoices.length > 1}
        now={now}
      />
    );
  } else {
    body = (
      <QueueView
        workspaceId={workspace.id}
        board={board}
        agents={agents}
        filter={activeFilter}
        selectedId={selectedId}
        onSelect={selectTask}
        onBoard={onBoard}
        onNewTask={openNewTask}
        onShowBoard={showBoard}
        now={now}
      />
    );
  }

  return (
    <GoalLinksContext.Provider value={goalLinks}>
      <div className="flex h-full w-full min-w-0 flex-col bg-pane-area text-foreground">
        <QueueBar
          board={board}
          busy={header.busy}
          view={view}
          onView={queueStore.setView}
          onMaxParallel={(n) =>
            board &&
            void header.run(() =>
              api.boardSet(workspace.id, { maxParallel: clampToBounds(n, board.limits.max_parallel) }),
            )
          }
          onTogglePause={() => board && void header.run(() => api.boardSet(workspace.id, { paused: !board.paused }))}
          onNewTask={openNewTask}
          filter={activeFilter}
          onFilter={setFilter}
          repos={repoChoices}
        />

        {(loadError || header.error) && (
          <p role="alert" className="flex-shrink-0 border-b px-4 py-1.5 text-xs text-destructive">
            {header.error ?? loadError}
          </p>
        )}

        <div className="flex min-h-0 flex-1">
          <main className="min-h-0 min-w-0 flex-1 overflow-hidden">{body}</main>
          {board && selected && (
            <TaskDetail
              key={selected.id}
              workspaceId={workspace.id}
              task={selected}
              board={board}
              agents={agents}
              onBoard={onBoard}
              onClose={clear}
              onOpenTerminal={onOpenSession}
              onSelectTask={selectTask}
              repos={detected}
              repoConfigs={workspace.repos}
              isTabOpen={isTabOpen}
              now={now}
            />
          )}
        </div>

        <NewTaskDialog
          open={newTaskOpen}
          workspace={workspace}
          board={board}
          agents={agents}
          onBoard={onBoard}
          onClose={() => setNewTaskOpen(false)}
          onOpenIntake={onOpenIntake}
          repos={detected}
          onCreated={onCreated}
        />
      </div>
    </GoalLinksContext.Provider>
  );
}
