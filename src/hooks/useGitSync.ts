import { useEffect } from "react";
import { refreshGitStatus, refreshVisibleGit } from "../app/git";
import { STATUS_POLL_MS } from "../lib/gitRefresh";
import { visibleWorkspaces, workspacesStore } from "../stores/workspaces";
import type { WorkspacesState } from "../stores/workspaces";
import { useStore } from "./useStore";
import { useTauriEvent } from "./useTauriEvent";

/** Chiave stabile dei workspace visibili: cambia solo se ne entrano o escono, non con il riordino. */
const visibleIdsKey = (s: WorkspacesState): string =>
  visibleWorkspaces(s)
    .map((w) => w.id)
    .sort()
    .join("\n");

/**
 * Stato Git dei workspace visibili nella sidebar, in `gitStore`: all'avvio e
 * quando l'elenco cambia, ogni `STATUS_POLL_MS`, quando la finestra torna in
 * primo piano e dopo un `board-update` del workspace (un task finito può aver
 * unito un branch). Gli archiviati non si leggono; il timer si ferma allo smontaggio.
 */
export function useGitSync(): void {
  const idsKey = useStore(workspacesStore, visibleIdsKey);

  useEffect(() => {
    refreshVisibleGit();
    const timer = setInterval(() => refreshVisibleGit(), STATUS_POLL_MS);
    const onFocus = (): void => refreshVisibleGit();
    window.addEventListener("focus", onFocus);
    return () => {
      clearInterval(timer);
      window.removeEventListener("focus", onFocus);
    };
  }, [idsKey]);

  useTauriEvent("board-update", (board) => refreshGitStatus(board.workspace_id));
}
