import { useCallback } from "react";
import type { GitBranchList } from "../../bindings/GitBranchList";
import { api } from "../../lib/tauri";
import { useLoaded } from "./useLoaded";
import type { Loaded } from "./useLoaded";

/** Branch di un repository; `reloadKey` li rilegge (pulsante "Aggiorna"). */
export function useGitBranches(workspaceId: string, repo: string, reloadKey: number): Loaded<GitBranchList> {
  const load = useCallback(
    () => api.gitBranches(workspaceId, repo),
    // `reloadKey` non entra nella chiamata: cambiare `load` e' cio' che la fa ripartire.
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [workspaceId, repo, reloadKey],
  );
  return useLoaded("branch git", load);
}
