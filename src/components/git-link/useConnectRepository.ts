import { useCallback, useEffect, useRef, useState } from "react";
import { cancelConnect, connectRepository } from "../../app/actions/gitLink";
import type { GitLinkRequest } from "../../bindings/GitLinkRequest";
import { errorMessage } from "../../lib/errors";

interface Running {
  workspaceId: string;
  repo: string;
}

export interface RepositoryConnection {
  running: boolean;
  error: string | null;
  /** Collega e dice se è riuscito; l'errore resta in `error`. */
  connect: (workspaceId: string, repo: string, request: GitLinkRequest) => Promise<boolean>;
  /** Ferma il collegamento in corso. */
  cancel: () => void;
  /** Dimentica l'errore, anche quello che il collegamento in corso potrebbe ancora dare. */
  clear: () => void;
}

/** Il collegamento di un repository: uno alla volta, annullato se chi lo mostra sparisce. */
export function useConnectRepository(): RepositoryConnection {
  const [running, setRunning] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const current = useRef<Running | null>(null);
  // Cresce a ogni `clear`: l'errore di un collegamento avviato prima non interessa più.
  const cleared = useRef(0);

  const cancel = useCallback(() => {
    if (current.current) cancelConnect(current.current.workspaceId, current.current.repo);
  }, []);
  useEffect(() => cancel, [cancel]);

  const connect = useCallback(async (workspaceId: string, repo: string, request: GitLinkRequest) => {
    if (current.current) {
      setError("un altro collegamento si sta ancora fermando: attendi qualche secondo e riprova.");
      return false;
    }
    const clearedBefore = cleared.current;
    current.current = { workspaceId, repo };
    setRunning(true);
    setError(null);
    try {
      await connectRepository(workspaceId, repo, request);
      return true;
    } catch (e) {
      if (cleared.current === clearedBefore) setError(errorMessage(e));
      return false;
    } finally {
      current.current = null;
      setRunning(false);
    }
  }, []);

  const clear = useCallback(() => {
    cleared.current += 1;
    setError(null);
  }, []);

  return { running, error, connect, cancel, clear };
}
