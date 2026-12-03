import { useCallback, useEffect, useMemo, useState } from "react";
import type { FilesRoot } from "../../bindings/FilesRoot";
import { report, errorMessage } from "../../lib/errors";
import { ROOT_DIR } from "../../lib/fileTree";
import type { DirState, LoadedDirs } from "../../lib/fileTree";
import { api } from "../../lib/tauri";

/** Una cartella letta per una certa generazione (`key`): una risposta di una generazione vecchia si scarta. */
interface DirSlot {
  key: string;
  state: DirState;
}

const LOADING: DirState = { status: "loading" };

export interface FileTree {
  dirs: LoadedDirs;
  expanded: ReadonlySet<string>;
  expand: (path: string) => void;
  collapse: (path: string) => void;
}

/**
 * Albero a caricamento pigro: legge la radice e, quando si apre una cartella, solo quella. Cambiando
 * `showIgnored` o `reloadKey` si rileggono la radice e le cartelle aperte, che restano aperte e
 * (finche' non arriva l'elenco nuovo) mostrano quello vecchio. Da usare con una `key` per vista:
 * cambiando radice si riparte da zero.
 */
export function useFileTree(workspaceId: string, root: FilesRoot, showIgnored: boolean, reloadKey: number): FileTree {
  const [slots, setSlots] = useState<ReadonlyMap<string, DirSlot>>(new Map());
  const [expanded, setExpanded] = useState<ReadonlySet<string>>(new Set());
  const generation = `${showIgnored}:${reloadKey}`;

  // Ogni cartella da mostrare (la radice e quelle aperte) dev'essere letta per la generazione corrente.
  useEffect(() => {
    const finish = (path: string, state: DirState) =>
      setSlots((prev) =>
        prev.get(path)?.key === generation ? new Map(prev).set(path, { key: generation, state }) : prev,
      );

    for (const path of [ROOT_DIR, ...expanded]) {
      if (slots.get(path)?.key === generation) continue;
      setSlots((prev) => new Map(prev).set(path, { key: generation, state: prev.get(path)?.state ?? LOADING }));
      api.filesList(workspaceId, root, path, showIgnored).then(
        (listing) => finish(path, { status: "ready", entries: listing.entries, truncated: listing.truncated }),
        (e: unknown) => {
          report("elenco della cartella", e);
          finish(path, { status: "error", message: errorMessage(e) });
        },
      );
    }
  }, [workspaceId, root, showIgnored, generation, expanded, slots]);

  const dirs = useMemo(
    () => new Map(Array.from(slots, ([path, slot]): [string, DirState] => [path, slot.state])),
    [slots],
  );

  const expand = useCallback((path: string) => {
    setExpanded((prev) => new Set(prev).add(path));
    // Riaprire una cartella che non si era riusciti a leggere e' il modo di riprovare.
    setSlots((prev) => {
      if (prev.get(path)?.state.status !== "error") return prev;
      const next = new Map(prev);
      next.delete(path);
      return next;
    });
  }, []);

  const collapse = useCallback((path: string) => {
    setExpanded((prev) => {
      const next = new Set(prev);
      next.delete(path);
      return next;
    });
  }, []);

  return { dirs, expanded, expand, collapse };
}
