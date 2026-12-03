// "Vista" della tab File: cio' che si sfoglia. Il checkout principale di ogni repository del
// workspace oppure il worktree di un task che ne ha ancora uno. Funzioni pure a zero dipendenze
// (solo i tipi dei bindings), importabili sia dall'app sia dai test `node --test`.

import type { AgentBot } from "../bindings/AgentBot.ts";
import type { FilesRoot } from "../bindings/FilesRoot.ts";
import type { TargetKind } from "../bindings/TargetKind.ts";
import type { TaskView } from "../bindings/TaskView.ts";
import { joinNativePath } from "./filePaths.ts";
import { ROOT_REPO } from "./taskForm.ts";
import { botName } from "./taskBot.ts";

export interface FileView {
  /** Identificatore stabile della vista (cambia solo se cambia cio' che si sfoglia). */
  id: string;
  root: FilesRoot;
  label: string;
  /** Percorso nativo assoluto della cartella radice. */
  rootPath: string;
  /** Il task di un worktree. */
  taskId: string | null;
}

export interface ViewsInput {
  workspace: { kind: TargetKind; path: string };
  /** Repository del workspace (`.` = la root), nell'ordine in cui compaiono. */
  repos: readonly string[];
  tasks: readonly Pick<TaskView, "id" | "title" | "status" | "bot" | "worktree">[];
  bots: readonly AgentBot[];
}

export function checkoutLabel(repo: string): string {
  return repo === ROOT_REPO ? "Checkout principale" : `Checkout: ${repo}`;
}

export function taskViewLabel(title: string, bot: string | null): string {
  return bot === null ? `Worktree: ${title}` : `Worktree: ${title} (${bot})`;
}

/** Le viste disponibili: prima i checkout, poi i worktree dei task attivi, nell'ordine della board. */
export function buildFileViews({ workspace, repos, tasks, bots }: ViewsInput): FileView[] {
  const checkouts = repos.map((repo): FileView => ({
    id: `repo:${repo}`,
    root: { kind: "repo", repo },
    label: checkoutLabel(repo),
    rootPath: joinNativePath(workspace.kind, workspace.path, repo === ROOT_REPO ? "" : repo),
    taskId: null,
  }));
  const worktrees: FileView[] = [];
  for (const task of tasks) {
    // Un task `done` ha il worktree in via di pulizia: non e' piu' una vista da offrire.
    if (!task.worktree || task.status === "done") continue;
    worktrees.push({
      id: `task:${task.id}`,
      root: { kind: "task", task_id: task.id },
      label: taskViewLabel(task.title, botName(bots, task.bot)),
      rootPath: task.worktree.path,
      taskId: task.id,
    });
  }
  return [...checkouts, ...worktrees];
}

/** La vista scelta, o la prima se non c'e' piu' (un worktree ripulito, un repository sparito). */
export function resolveView(views: readonly FileView[], id: string | null): FileView | null {
  return views.find((v) => v.id === id) ?? views[0] ?? null;
}
