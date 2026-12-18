import { useEffect } from "react";
import { refreshDueIdentities } from "../app/gitIdentities";
import { visibleFoldersKey, workspacesStore } from "../stores/workspaces";
import { useStore } from "./useStore";

/**
 * Utente git dei workspace visibili, in `gitIdentitiesStore`: all'avvio, quando cambia l'elenco o la cartella di
 * un workspace e, per i dati più vecchi di `IDENTITIES_MAX_AGE_MS`, quando la finestra torna in primo piano.
 */
export function useGitIdentitySync(): void {
  const foldersKey = useStore(workspacesStore, visibleFoldersKey);

  useEffect(() => refreshDueIdentities(), [foldersKey]);

  useEffect(() => {
    const onFocus = (): void => refreshDueIdentities();
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, []);
}
