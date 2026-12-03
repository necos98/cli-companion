import { useCallback } from "react";
import { sameBranchLabel, terminalBranch, worktreeBranchOf } from "../lib/gitInfo";
import type { BranchLabel } from "../lib/gitInfo";
import { boardsStore } from "../stores/boards";
import { gitStatusOf, gitStore } from "../stores/git";
import { useStores } from "./useStore";

const BRANCH_STORES = [boardsStore, gitStore] as const;

/**
 * Branch del terminale `tabKey` di un workspace: quello del worktree se è il
 * worker di un task, altrimenti quello del checkout principale. `null` per una
 * cartella senza git o con lo stato non ancora letto.
 */
export function useTerminalBranch(tabKey: string, workspaceId: string): BranchLabel | null {
  const compute = useCallback(
    () =>
      terminalBranch(
        worktreeBranchOf(boardsStore.getState().boards[workspaceId]?.tasks ?? [], tabKey),
        gitStatusOf(gitStore.getState(), workspaceId),
      ),
    [tabKey, workspaceId],
  );
  return useStores(BRANCH_STORES, compute, sameBranchLabel);
}
