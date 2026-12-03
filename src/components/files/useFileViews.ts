import { useMemo, useState } from "react";
import { useStore } from "../../hooks/useStore";
import { buildFileViews, resolveView } from "../../lib/fileViews";
import type { FileView } from "../../lib/fileViews";
import type { Workspace } from "../../lib/tauri";
import { ROOT_REPO, repoOptions } from "../../lib/taskForm";
import { boardsStore } from "../../stores/boards";
import { useTaskLookup } from "../git/useTaskLookup";
import { useWorkspaceRepos } from "../tasks/useWorkspaceRepos";

export interface FileViews {
  views: readonly FileView[];
  /** La vista scelta, o il primo checkout se quella scelta non c'e' piu' (worktree ripulito). */
  view: FileView;
  select: (id: string) => void;
}

/** Cosa si puo' sfogliare nel workspace: i checkout dei repository e i worktree dei task attivi. */
export function useFileViews(workspace: Workspace): FileViews {
  const workspaceId = workspace.id;
  const detected = useWorkspaceRepos(workspaceId);
  const tasks = useStore(boardsStore, (s) => s.boards[workspaceId]?.tasks);
  const { bots } = useTaskLookup(workspaceId);
  const [chosen, setChosen] = useState<string | null>(null);

  const views = useMemo(() => {
    const options = repoOptions(tasks ?? [], detected);
    return buildFileViews({
      workspace,
      repos: options.length > 0 ? options : [ROOT_REPO],
      tasks: tasks ?? [],
      bots,
    });
  }, [workspace, tasks, detected, bots]);

  // C'e' sempre almeno il checkout della root: `resolveView` non restituisce mai null qui.
  const view = resolveView(views, chosen) as FileView;
  return { views, view, select: setChosen };
}
