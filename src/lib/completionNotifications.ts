import type { BoardView, Task } from "./board.ts";
import type { CompletionNotifications } from "../bindings/CompletionNotifications.ts";
import type { ProjectView } from "./project.ts";
import { proposalTaskProgress } from "./chatProposals.ts";

type CompletionKind = Exclude<keyof CompletionNotifications, "sound">;

export interface CompletionTarget {
  workspace_id: string;
  kind: CompletionKind;
  id: string;
}

export interface Completion extends CompletionTarget {
  title: string;
  taskIds: string[];
  liveTaskIds: string[];
  workSince: number;
}

export function taskSucceeded(task: Pick<Task, "status" | "report">): boolean {
  return task.status === "done" && task.report?.verdict !== "issues" && task.report?.status !== "failed";
}

/** I task che sono appena passati a un esito positivo. La prima lettura è il riferimento iniziale. */
export function newlySucceeded(before: BoardView | undefined, after: BoardView): Task[] {
  if (!before) return [];
  const previous = new Map(before.tasks.map((task) => [task.id, task]));
  return after.tasks.filter((task) => {
    const old = previous.get(task.id);
    return taskSucceeded(task) && (!old || old.created_at !== task.created_at || !taskSucceeded(old));
  });
}

function projectCompletions(board: BoardView, project: ProjectView): Completion[] {
  const byId = new Map(board.tasks.map((task) => [task.id, task]));
  const tasksByGoal = new Map<string, Task[]>();
  const unsuccessful = new Map<string, Set<string>>();

  for (const task of board.tasks) {
    if (task.goal === undefined) continue;
    const tasks = tasksByGoal.get(task.goal) ?? [];
    tasks.push(task);
    tasksByGoal.set(task.goal, tasks);
  }
  for (const event of project.history) {
    if (event.author.kind !== "task") continue;
    const goal = event.refs.find((ref) => ref.entity === "goal");
    if (!goal) continue;
    const ids = unsuccessful.get(goal.id) ?? new Set<string>();
    if (event.kind === "task_completed") ids.delete(event.author.id);
    if (event.kind === "task_failed" || event.kind === "review_issues") ids.add(event.author.id);
    unsuccessful.set(goal.id, ids);
  }

  const goals = new Map<string, Completion>();
  for (const goal of project.goals) {
    if (goal.state === "dropped") continue;
    const tasks = tasksByGoal.get(goal.id) ?? [];
    if (tasks.some((task) => !taskSucceeded(task))) continue;
    const failures = new Set([...(goal.unsuccessful_tasks ?? []), ...(unsuccessful.get(goal.id) ?? [])]);
    if ([...failures].some((id) => byId.get(id)?.goal !== goal.id)) continue;
    const taskIds = [...new Set([...tasks.map((task) => task.id), ...goal.completions.map((entry) => entry.task_id)])];
    if (taskIds.length === 0) continue;
    goals.set(goal.id, {
      workspace_id: board.workspace_id,
      kind: "goal",
      id: goal.id,
      title: goal.title,
      taskIds,
      liveTaskIds: tasks.map((task) => task.id),
      workSince: tasks.reduce((latest, task) => Math.max(latest, task.created_at), 0),
    });
  }

  const milestones: Completion[] = [];
  for (const milestone of project.milestones) {
    const active = project.goals.filter((goal) => goal.milestone === milestone.id && goal.state !== "dropped");
    if (active.length === 0 || !active.every((goal) => goals.has(goal.id))) continue;
    const taskIds = [...new Set(active.flatMap((goal) => goals.get(goal.id)?.taskIds ?? []))];
    milestones.push({
      workspace_id: board.workspace_id,
      kind: "milestone",
      id: milestone.id,
      title: milestone.title,
      taskIds,
      liveTaskIds: active.flatMap((goal) => goals.get(goal.id)?.liveTaskIds ?? []),
      workSince: Math.max(...active.map((goal) => goals.get(goal.id)?.workSince ?? 0)),
    });
  }
  return [...milestones, ...goals.values()];
}

export function completedScopes(
  board: BoardView,
  project: ProjectView | undefined,
  triggers: ReadonlySet<string>,
): Completion[] {
  const completions = project?.enabled ? projectCompletions(board, project) : [];
  for (const proposal of board.proposal_history ?? []) {
    if (proposal.kind !== "task" || proposal.decision !== "accepted" || proposal.task_ids.length === 0) continue;
    const progress = proposalTaskProgress(proposal, board.tasks);
    if (progress.successful === progress.total) {
      completions.push({
        workspace_id: board.workspace_id,
        kind: "group",
        id: proposal.id,
        title: proposal.title,
        taskIds: proposal.task_ids,
        liveTaskIds: progress.visible.map((task) => task.id),
        workSince: proposal.decided_at,
      });
    }
  }
  return completions.filter((completion) => completion.liveTaskIds.some((id) => triggers.has(id)));
}

/** Per ogni task appena concluso prevale la notifica più ampia tra quelle abilitate. */
export function chooseCompletions(
  completed: Completion[],
  triggers: ReadonlySet<string>,
  enabled: CompletionNotifications,
): Completion[] {
  const covered = new Set<string>();
  return completed.filter((entry) => {
    if (!enabled[entry.kind]) return false;
    const relevant = entry.liveTaskIds.filter((id) => triggers.has(id));
    if (relevant.every((id) => covered.has(id))) return false;
    for (const id of relevant) covered.add(id);
    return true;
  });
}

export function completionKey(entry: Completion): string {
  return JSON.stringify([entry.workspace_id, entry.kind, entry.id, entry.workSince, [...entry.taskIds].sort()]);
}
