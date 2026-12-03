import { useEffect, useState } from "react";
import { errorMessage, report } from "../../lib/errors";
import { api } from "../../lib/tauri";
import { ROOT_REPO } from "../../lib/taskForm";
import { gitStore } from "../../stores/git";

/** Se la cartella scelta e' un repository git: `unknown` finche' non si e' letto, poi `repo`, `not-repo` o `error`. */
export type RepoCheck =
  { kind: "unknown" } | { kind: "repo" } | { kind: "not-repo" } | { kind: "error"; message: string };

const UNKNOWN: RepoCheck = { kind: "unknown" };

/**
 * Controlla che `repo` sia un repository git. Cambiando repository si riparte da `unknown`;
 * rileggendo (`reloadKey`) il risultato precedente resta finche' non ne arriva uno nuovo, cosi'
 * "Aggiorna" non fa sparire le sotto-viste. La root aggiorna anche lo stato della sidebar.
 */
export function useRepoCheck(workspaceId: string, repo: string, reloadKey: number): RepoCheck {
  const [state, setState] = useState<{ scope: string; check: RepoCheck }>({ scope: "", check: UNKNOWN });
  const scope = JSON.stringify([workspaceId, repo]);

  useEffect(() => {
    let current = true;
    api.gitStatusSummary(workspaceId, repo).then(
      (status) => {
        if (!current) return;
        if (repo === ROOT_REPO) gitStore.setStatus(workspaceId, status);
        setState({ scope, check: status.is_repo ? { kind: "repo" } : { kind: "not-repo" } });
      },
      (e: unknown) => {
        if (!current) return;
        report("stato git del repository", e);
        setState({ scope, check: { kind: "error", message: errorMessage(e) } });
      },
    );
    return () => {
      current = false;
    };
  }, [workspaceId, repo, reloadKey, scope]);

  return state.scope === scope ? state.check : UNKNOWN;
}
