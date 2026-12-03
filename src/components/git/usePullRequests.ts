import { useCallback, useRef } from "react";
import type { GitPullRequestFilter } from "../../bindings/GitPullRequestFilter";
import type { GitPullRequestsResult } from "../../bindings/GitPullRequestsResult";
import { api } from "../../lib/tauri";
import { ROOT_REPO } from "../../lib/taskForm";
import { gitStore } from "../../stores/git";
import { useLoaded } from "./useLoaded";
import type { Loaded } from "./useLoaded";

/**
 * Pull request di un repository. Il backend le tiene in cache per poco: la rilettura forzata
 * avviene solo quando cambia `reloadKey` (pulsante "Aggiorna"), non cambiando filtro. Leggendo
 * le aperte della root si aggiorna anche il conteggio della sidebar (`gitStore`).
 */
export function usePullRequests(
  workspaceId: string,
  repo: string,
  filter: GitPullRequestFilter,
  reloadKey: number,
): Loaded<GitPullRequestsResult> {
  const forcedFor = useRef(0);
  const load = useCallback(async () => {
    const force = reloadKey !== forcedFor.current;
    forcedFor.current = reloadKey;
    const result = await api.gitPullRequests(workspaceId, repo, filter, force);
    if (repo === ROOT_REPO && filter === "open") {
      gitStore.setOpenPrs(workspaceId, result.status === "ok" ? result.pull_requests.length : null);
    }
    return result;
  }, [workspaceId, repo, filter, reloadKey]);
  return useLoaded("pull request", load);
}
