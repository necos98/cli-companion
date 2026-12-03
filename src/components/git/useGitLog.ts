import { useCallback, useEffect, useRef, useState } from "react";
import type { GitCommit } from "../../bindings/GitCommit";
import { filterFromValue } from "../../lib/gitBranches";
import { LOG_PAGE_SIZE, appendCommitPage, hasMorePages } from "../../lib/gitLogPages";
import { errorMessage, report } from "../../lib/errors";
import { api } from "../../lib/tauri";

export interface GitLogState {
  commits: readonly GitCommit[];
  /** Prima pagina: `loading` (anche mentre si rilegge dopo "aggiorna"), `ready` o `error`. */
  status: "loading" | "ready" | "error";
  /** Errore della prima pagina o di "carica altri". */
  error: string | null;
  hasMore: boolean;
  loadingMore: boolean;
}

const EMPTY: GitLogState = { commits: [], status: "loading", error: null, hasMore: false, loadingMore: false };

const scopeOf = (workspaceId: string, repo: string, filterKey: string): string =>
  JSON.stringify([workspaceId, repo, filterKey]);

/**
 * Storia di un repository a pagine da `LOG_PAGE_SIZE`. Cambiare repository o filtro riparte da
 * capo; `reloadKey` rilegge la prima pagina tenendo a vista l'elenco finche' non arriva. Le risposte
 * di una richiesta superata si scartano. `filterKey` e' il valore del filtro (`filterValue`).
 */
export function useGitLog(workspaceId: string, repo: string, filterKey: string, reloadKey: number) {
  const [state, setState] = useState<{ scope: string; log: GitLogState }>({ scope: "", log: EMPTY });
  const generation = useRef(0);
  const moreInFlight = useRef(false);
  const scope = scopeOf(workspaceId, repo, filterKey);

  useEffect(() => {
    const mine = ++generation.current;
    moreInFlight.current = false;
    setState((prev) => ({
      scope,
      log: prev.scope === scope ? { ...prev.log, status: "loading", error: null, loadingMore: false } : EMPTY,
    }));
    api.gitLog(workspaceId, repo, filterFromValue(filterKey), 0, LOG_PAGE_SIZE).then(
      (page) => {
        if (mine !== generation.current) return;
        setState({
          scope,
          log: { commits: page, status: "ready", error: null, hasMore: hasMorePages(page), loadingMore: false },
        });
      },
      (e: unknown) => {
        if (mine !== generation.current) return;
        report("storia git", e);
        setState((prev) => ({ scope, log: { ...prev.log, status: "error", error: errorMessage(e) } }));
      },
    );
    // Nessuna pulizia: la richiesta successiva alza `generation` e rende stantia questa.
  }, [workspaceId, repo, filterKey, reloadKey, scope]);

  const { log } = state;
  const loadedCount = log.commits.length;
  const canLoadMore = log.status === "ready" && log.hasMore;

  const loadMore = useCallback(() => {
    if (!canLoadMore || moreInFlight.current) return;
    moreInFlight.current = true;
    const mine = generation.current;
    setState((prev) => ({ ...prev, log: { ...prev.log, loadingMore: true, error: null } }));
    api.gitLog(workspaceId, repo, filterFromValue(filterKey), loadedCount, LOG_PAGE_SIZE).then(
      (page) => {
        if (mine !== generation.current) return;
        moreInFlight.current = false;
        setState((prev) => ({
          ...prev,
          log: {
            ...prev.log,
            commits: appendCommitPage(prev.log.commits, page),
            hasMore: hasMorePages(page),
            loadingMore: false,
          },
        }));
      },
      (e: unknown) => {
        if (mine !== generation.current) return;
        moreInFlight.current = false;
        report("storia git (altri commit)", e);
        setState((prev) => ({ ...prev, log: { ...prev.log, loadingMore: false, error: errorMessage(e) } }));
      },
    );
  }, [canLoadMore, loadedCount, workspaceId, repo, filterKey]);

  // Nel render prima dell'effetto lo stato e' ancora quello del repository o filtro precedente.
  return { ...(state.scope === scope ? log : EMPTY), loadMore };
}
