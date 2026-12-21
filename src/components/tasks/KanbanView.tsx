import { useCallback, useMemo, useState } from "react";
import type { DragEvent } from "react";
import KanbanCard from "./KanbanCard";
import KanbanColumn from "./KanbanColumn";
import ProposalsColumn from "./ProposalsColumn";
import { useCommand } from "./useDetailCommand";
import { isParallel, statusDotClass } from "../../lib/board";
import type { BoardView, Task } from "../../lib/board";
import {
  acceptsDrop,
  dragIntent,
  kanbanColumnOf,
  kanbanColumns,
  proposalsToAccept,
  reorderTarget,
} from "../../lib/taskViews";
import type { DragIntent, KanbanColumnKey } from "../../lib/taskViews";
import type { TaskAgents } from "../../lib/taskAgent";
import type { QueueFilter } from "../../lib/taskQueue";
import { api } from "../../lib/tauri";

interface Props {
  workspaceId: string;
  board: BoardView;
  /** Agenti del workspace: badge e motivo di un agente non pronto sulle card. */
  agents: TaskAgents;
  /** I task da mostrare (la coda dopo i filtri); il riordino conta sempre la coda intera. */
  visible: Task[];
  /** Il filtro della sezione: sceglie anche le proposte da mostrare. */
  filter: QueueFilter;
  selectedId: string | null;
  onSelect: (id: string) => void;
  onBoard: (board: BoardView) => void;
  /** Workspace con più repository: le card mostrano il repo. */
  showRepo: boolean;
  now: number;
}

interface Drag {
  id: string;
  /** Colonna di partenza. */
  column: KanbanColumnKey;
  intent: DragIntent | null;
}

/** Posizione di rilascio sopra/sotto una card della coda. */
interface Hover {
  id: string;
  after: boolean;
}

const EMPTY_TEXT = "Nessun task";

/**
 * Bacheca: Da accettare (le proposte di task in attesa, solo se ce ne sono; si decidono sul posto e non
 * si trascinano), Da fare (ordine di partenza, poi gli stand-by), In corso, Fatto (ultimi 7 giorni),
 * Fallito (solo se non vuota). Drag & drop HTML5: riordino dentro Da fare
 * (`task_move`) e Fallito → Da fare = Riprova.
 */
export default function KanbanView({
  workspaceId,
  board,
  agents,
  visible,
  filter,
  selectedId,
  onSelect,
  onBoard,
  showRepo,
  now,
}: Props) {
  const cols = useMemo(() => kanbanColumns(visible, now), [visible, now]);
  const toAccept = useMemo(() => proposalsToAccept(board.proposals, filter), [board.proposals, filter]);
  const queueIds = useMemo(() => board.tasks.filter((t) => t.status === "queued").map((t) => t.id), [board.tasks]);
  const runningTotal = useMemo(() => board.tasks.filter((t) => t.status === "running").length, [board.tasks]);

  const { run, error, clearError } = useCommand(onBoard);
  const [drag, setDrag] = useState<Drag | null>(null);
  const [hover, setHover] = useState<Hover | null>(null);

  const endDrag = useCallback(() => {
    setDrag(null);
    setHover(null);
  }, []);

  const onDragStart = useCallback(
    (e: DragEvent<HTMLButtonElement>, task: Task) => {
      e.dataTransfer.setData("text/plain", task.id);
      e.dataTransfer.effectAllowed = "move";
      clearError();
      setDrag({ id: task.id, column: kanbanColumnOf(task.status), intent: dragIntent(task) });
    },
    [clearError],
  );

  // Sopra una card della coda: dice se il rilascio cadrebbe prima o dopo di lei.
  const onCardDragOver = useCallback(
    (e: DragEvent<HTMLButtonElement>, task: Task) => {
      if (drag?.intent !== "reorder" || !task.can_reorder) return;
      e.preventDefault();
      e.stopPropagation();
      e.dataTransfer.dropEffect = "move";
      if (task.id === drag.id) {
        setHover(null);
        return;
      }
      const r = e.currentTarget.getBoundingClientRect();
      const after = e.clientY > r.top + r.height / 2;
      setHover((prev) => (prev && prev.id === task.id && prev.after === after ? prev : { id: task.id, after }));
    },
    [drag],
  );

  const onQueueDragOver = (e: DragEvent<HTMLElement>) => {
    if (!drag || !acceptsDrop(drag.intent, "queued")) return;
    e.preventDefault();
    e.dataTransfer.dropEffect = "move";
    if (hover) setHover(null);
  };

  const onQueueDrop = (e: DragEvent<HTMLElement>) => {
    e.preventDefault();
    const d = drag;
    const h = hover;
    endDrag();
    if (!d || !acceptsDrop(d.intent, "queued")) return;
    if (d.intent === "retry") {
      void run(() => api.taskAction(workspaceId, d.id, "retry"));
      return;
    }
    const target = reorderTarget(queueIds, d.id, h?.id ?? null, h?.after ?? true);
    if (target) void run(() => api.taskMove(workspaceId, d.id, target.beforeId));
  };

  const columnProps = (key: KanbanColumnKey) => ({
    accepting: drag !== null && acceptsDrop(drag.intent, key),
    dimmed: drag !== null && !acceptsDrop(drag.intent, key) && key !== drag.column,
  });

  const card = (t: Task, queued = false) => (
    <KanbanCard
      key={t.id}
      task={t}
      tasks={board.tasks}
      agents={agents}
      now={now}
      selected={t.id === selectedId}
      showRepo={showRepo}
      dropEdge={queued && hover?.id === t.id ? (hover.after ? "after" : "before") : null}
      dragging={drag?.id === t.id}
      onSelect={onSelect}
      onDragStart={onDragStart}
      onDragEnd={endDrag}
      onDragOver={queued ? onCardDragOver : undefined}
    />
  );

  const empty = <p className="px-1 py-2 text-xs text-muted-foreground">{EMPTY_TEXT}</p>;
  const dropArea = drag && acceptsDrop(drag.intent, "queued") && (
    <div className="rounded-lg border border-dashed border-primary px-3.5 py-3.5 text-center text-xs text-primary">
      {drag.intent === "retry" ? "Rilascia qui per riprovare" : "Rilascia qui"}
    </div>
  );

  return (
    <div className="flex h-full min-h-0 flex-col">
      {error && (
        <p role="alert" className="flex-shrink-0 border-b px-4 py-1.5 text-xs text-destructive">
          {error}
        </p>
      )}
      <div className="flex min-h-0 flex-1 gap-3 overflow-x-auto p-4">
        <ProposalsColumn
          workspaceId={workspaceId}
          board={board}
          agents={agents}
          toAccept={toAccept}
          dimmed={drag !== null}
          onBoard={onBoard}
        />

        <KanbanColumn
          label="Da fare"
          dotClass={statusDotClass("queued")}
          count={cols.queued.length}
          hint="in ordine di partenza"
          {...columnProps("queued")}
          onDragOver={onQueueDragOver}
          onDrop={onQueueDrop}
          footer={dropArea}
        >
          {cols.queued.map((t) => card(t, t.status === "queued"))}
          {cols.queued.length === 0 && !dropArea && empty}
        </KanbanColumn>

        <KanbanColumn
          label="In corso"
          dotClass={statusDotClass("running")}
          count={cols.running.length}
          hint={isParallel(board.delivery) ? `${runningTotal} di ${board.max_parallel}` : undefined}
          {...columnProps("running")}
        >
          {cols.running.map((t) => card(t))}
          {cols.running.length === 0 && empty}
        </KanbanColumn>

        <KanbanColumn
          label="Fatto"
          dotClass={statusDotClass("done")}
          count={cols.done.length}
          hint="ultimi 7 giorni"
          {...columnProps("done")}
          footer={
            cols.doneOlder > 0 && (
              <p className="px-1 py-1.5 text-xs text-muted-foreground">
                {cols.doneOlder === 1
                  ? "1 fatto più vecchio non si mostra"
                  : `${cols.doneOlder} fatti più vecchi non si mostrano`}
              </p>
            )
          }
        >
          {cols.done.map((t) => card(t))}
          {cols.done.length === 0 && empty}
        </KanbanColumn>

        {cols.failed.length > 0 && (
          <KanbanColumn
            label="Fallito"
            dotClass={statusDotClass("failed")}
            count={cols.failed.length}
            {...columnProps("failed")}
          >
            {cols.failed.map((t) => card(t))}
          </KanbanColumn>
        )}
      </div>
    </div>
  );
}
