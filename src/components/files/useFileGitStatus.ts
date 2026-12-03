import { useEffect, useMemo, useState } from "react";
import type { FilesGitStatus } from "../../bindings/FilesGitStatus";
import type { FilesRoot } from "../../bindings/FilesRoot";
import { report } from "../../lib/errors";
import { buildGitIndex, EMPTY_GIT_INDEX } from "../../lib/fileGit";
import type { GitIndex } from "../../lib/fileGit";
import { api } from "../../lib/tauri";

export interface FileGitStatus {
  index: GitIndex;
  /** I cambiamenti sono troppi: alcuni badge possono mancare. */
  truncated: boolean;
}

const NO_STATUS: FileGitStatus = { index: EMPTY_GIT_INDEX, truncated: false };

/**
 * Stato git della radice: una chiamata per vista e per aggiornamento (`reloadKey`). Rileggendo
 * restano i badge precedenti finche' non ne arrivano di nuovi, cosi' non lampeggiano. Un errore
 * si registra e basta: i badge sono un contorno, l'albero resta usabile senza.
 */
export function useFileGitStatus(workspaceId: string, root: FilesRoot, reloadKey: number): FileGitStatus {
  const [status, setStatus] = useState<FilesGitStatus | null>(null);

  useEffect(() => {
    let current = true;
    api.filesGitStatus(workspaceId, root).then(
      (next) => {
        if (current) setStatus(next);
      },
      (e: unknown) => {
        if (!current) return;
        report("stato git dei file", e);
        setStatus(null);
      },
    );
    return () => {
      current = false;
    };
  }, [workspaceId, root, reloadKey]);

  return useMemo(
    () => (status ? { index: buildGitIndex(status.changes), truncated: status.truncated } : NO_STATUS),
    [status],
  );
}
