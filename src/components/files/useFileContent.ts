import { useCallback } from "react";
import type { FilesContent } from "../../bindings/FilesContent";
import type { FilesRoot } from "../../bindings/FilesRoot";
import { api } from "../../lib/tauri";
import { useLoaded } from "../git/useLoaded";
import type { Loaded } from "../git/useLoaded";

/** Contenuto di un file della vista; si rilegge quando cambia `reloadKey` (il pulsante "Aggiorna"). */
export function useFileContent(
  workspaceId: string,
  root: FilesRoot,
  relPath: string,
  reloadKey: number,
): Loaded<FilesContent> {
  const load = useCallback(
    () => api.filesRead(workspaceId, root, relPath),
    // `reloadKey` non entra nella chiamata: cambiare `load` e' cio' che fa rileggere il file.
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [workspaceId, root, relPath, reloadKey],
  );
  return useLoaded("lettura del file", load);
}
