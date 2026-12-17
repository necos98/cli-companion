import { chooseCompletions, completedScopes, completionKey, newlySucceeded } from "../lib/completionNotifications";
import type { Completion, CompletionTarget } from "../lib/completionNotifications";
import { report } from "../lib/errors";
import { playNotifySound } from "../lib/notifySound";
import { noticeStore } from "../lib/notices";
import { notifyCompletionIfUnfocused } from "../lib/systemNotify";
import { api } from "../lib/tauri";
import { boardsStore } from "../stores/boards";
import { notifySoundsStore } from "../stores/notifySounds";
import { projectsStore } from "../stores/project";
import { queueStore } from "../stores/queue";
import { workspacesStore } from "../stores/workspaces";
import { focusChatProposal } from "./actions/chatProposals";
import { openManager } from "./actions/view";

const TITLES: Record<CompletionTarget["kind"], string> = {
  group: "Gruppo di task completato",
  goal: "Task dell’obiettivo completati",
  milestone: "Task della milestone completati",
};

/** Un breve intervallo per raccogliere gli aggiornamenti di board e progetto insieme. */
const BATCH_MS = 100;

export function openCompletion(target: CompletionTarget): void {
  const { workspace_id: workspaceId, kind, id } = target;
  if (!workspacesStore.get(workspaceId)) return;
  if (kind !== "group") {
    queueStore.setView("plan");
    openManager(workspaceId, { roadmap: { kind, id } });
    return;
  }

  const board = boardsStore.getState().boards[workspaceId];
  const proposal = board?.proposal_history?.find((entry) => entry.kind === "task" && entry.id === id);
  if (proposal?.source_tab && focusChatProposal(proposal.source_tab, id)) return;
  const task = proposal
    ? board?.tasks.find((task) => task.created_at === proposal.decided_at && proposal.task_ids.includes(task.id))
    : undefined;
  queueStore.setView("board");
  openManager(workspaceId, task ? { taskId: task.id } : undefined);
}

async function showCompletion(entry: Completion): Promise<void> {
  const { workspace_id, id, kind } = entry;
  const target: CompletionTarget = { workspace_id, id, kind };
  const title = TITLES[kind];
  const workspace = workspacesStore.get(workspace_id)?.name;
  const count = entry.taskIds.length;
  const body = [entry.title, `${count}/${count} task`, workspace].filter(Boolean).join(" · ");
  if (await notifyCompletionIfUnfocused(target, title, body)) return;
  noticeStore.push({
    key: completionKey(entry),
    level: "success",
    title,
    text: body,
    onOpen: () => openCompletion(target),
  });
}

/** Osserva le viste già ordinate per revisione e segnala solo nuove conclusioni. */
export function watchCompletionNotifications(): () => void {
  let boards = boardsStore.getState().boards;
  const pending = new Map<string, Set<string>>();
  const seen = new Set<string>();
  let timer: ReturnType<typeof setTimeout> | undefined;
  let flushing = false;
  let stopped = false;

  const schedule = () => {
    if (pending.size === 0 || timer !== undefined || flushing || stopped) return;
    timer = setTimeout(() => {
      timer = undefined;
      void flush();
    }, BATCH_MS);
  };

  async function flush() {
    const soundSettings = notifySoundsStore.getState();
    if (!soundSettings.loaded && !soundSettings.loadError) return;
    const { boards } = boardsStore.getState();
    const projects = projectsStore.getState();
    const batches: { completions: Completion[]; triggers: Set<string> }[] = [];

    for (const [workspaceId, triggers] of pending) {
      const workspace = workspacesStore.get(workspaceId);
      const project = workspace?.project_enabled ? projects.views[workspaceId] : undefined;
      if (workspace?.project_enabled && !project && !projects.errors[workspaceId]) continue;
      pending.delete(workspaceId);
      const board = boards[workspaceId];
      if (!board || !workspace) continue;
      const completions = completedScopes(board, project, triggers).filter((entry) => !seen.has(completionKey(entry)));
      if (completions.length > 0) batches.push({ completions, triggers });
    }

    const keys = batches.flatMap(({ completions }) => completions.map(completionKey));
    if (keys.length === 0) return;
    flushing = true;
    try {
      const claimed = new Set(await api.claimCompletionNotices(keys));
      for (const key of keys) seen.add(key);
      if (stopped) return;

      const enabled = notifySoundsStore.getState().sounds.completion_notifications;
      const selected = batches.flatMap(({ completions, triggers }) =>
        chooseCompletions(
          completions.filter((entry) => claimed.has(completionKey(entry))),
          triggers,
          enabled,
        ),
      );
      if (selected.length > 0 && enabled.sound) playNotifySound("completion");
      for (const entry of selected) void showCompletion(entry);
    } catch (error) {
      report("registrazione delle notifiche di completamento", error, { notify: true });
    } finally {
      flushing = false;
      schedule();
    }
  }

  const unsubscribeBoards = boardsStore.subscribe(() => {
    const updated = boardsStore.getState().boards;
    if (boards === updated) return;
    for (const [workspaceId, board] of Object.entries(updated)) {
      if (boards[workspaceId] === board) continue;
      const succeeded = newlySucceeded(boards[workspaceId], board);
      if (succeeded.length === 0) continue;
      const triggers = pending.get(workspaceId) ?? new Set<string>();
      for (const task of succeeded) triggers.add(task.id);
      pending.set(workspaceId, triggers);
    }
    boards = updated;
    schedule();
  });
  const unsubscribeProjects = projectsStore.subscribe(schedule);
  const unsubscribeSounds = notifySoundsStore.subscribe(schedule);
  const unsubscribeWorkspaces = workspacesStore.subscribe(schedule);
  return () => {
    stopped = true;
    clearTimeout(timer);
    unsubscribeBoards();
    unsubscribeProjects();
    unsubscribeSounds();
    unsubscribeWorkspaces();
  };
}
