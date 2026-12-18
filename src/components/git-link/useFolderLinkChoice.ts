// A che cosa è collegata una cartella e il collegamento che l'utente sta preparando, condivisi da "Nuovo
// workspace" e dalle Impostazioni.

import { useCallback, useEffect, useMemo, useState } from "react";
import { checkAddress } from "../../app/actions/gitLink";
import type { GitFolder } from "../../bindings/GitFolder";
import type { GitFolderLinks } from "../../bindings/GitFolderLinks";
import type { GitLinkRequest } from "../../bindings/GitLinkRequest";
import { linkRequest, newLinkDraft } from "../../lib/gitLink";
import type { LinkDraft } from "../../lib/gitLink";
import { ROOT_REPO } from "../../lib/taskForm";
import { api } from "../../lib/tauri";
import { folderName } from "../../lib/workspaceSearch";
import { useLoaded } from "../git/useLoaded";
import type { Loaded } from "../git/useLoaded";

/** Attesa prima di leggere una cartella: il percorso si può star scrivendo. */
const READ_DELAY_MS = 400;
const NO_LINKS: GitFolderLinks = { repos: [], unread: 0 };

export interface EditedLink {
  repo: string;
  draft: LinkDraft;
}

export interface FolderLinkChoice {
  /** La cartella letta; `null` finché non se ne indica una. */
  folder: GitFolder | null;
  links: Loaded<GitFolderLinks>;
  /** Il repository che si sta collegando. */
  editing: EditedLink | null;
  start: (repo: string) => void;
  stop: () => void;
  change: (update: (draft: LinkDraft) => LinkDraft) => void;
  /** La richiesta pronta, o `null` se non si collega nulla. Fallisce con ciò che manca. */
  prepare: () => Promise<{ repo: string; request: GitLinkRequest } | null>;
  /** Rilegge la cartella e chiude il modulo. */
  reload: () => void;
}

/** `wanted`: la cartella indicata adesso; se ne cambia il valore la lettura e il modulo ripartono. */
export function useFolderLinkChoice(wanted: GitFolder | null): FolderLinkChoice {
  const wantedKey = JSON.stringify(wanted);
  const [key, setKey] = useState(wantedKey);
  const [revision, setRevision] = useState(0);
  const [edited, setEdited] = useState<(EditedLink & { key: string }) | null>(null);

  useEffect(() => {
    const timer = setTimeout(() => setKey(wantedKey), READ_DELAY_MS);
    return () => clearTimeout(timer);
  }, [wantedKey]);

  const folder = useMemo(() => JSON.parse(key) as GitFolder | null, [key]);
  const load = useCallback(
    () => (folder ? api.gitFolderLinks(folder) : Promise.resolve(NO_LINKS)),
    // `revision` forza la rilettura della stessa cartella.
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [folder, revision],
  );
  const links = useLoaded("collegamento git della cartella", load);

  // Un modulo aperto su un'altra cartella non vale per questa.
  const editing = edited?.key === wantedKey ? edited : null;
  const stop = useCallback(() => setEdited(null), []);
  const change = useCallback(
    (update: (draft: LinkDraft) => LinkDraft) => setEdited((e) => e && { ...e, draft: update(e.draft) }),
    [],
  );

  return {
    folder: key === wantedKey ? folder : null,
    links: key === wantedKey ? links : { status: "loading" },
    editing,
    start: (repo) => {
      const name = repo === ROOT_REPO ? (folder?.path ?? "") : repo;
      setEdited({ key: wantedKey, repo, draft: newLinkDraft(folderName(name)) });
    },
    stop,
    change,
    prepare: async () => {
      if (!editing || !wanted) return null;
      const applyTo = await checkAddress(wanted, editing.draft);
      change(applyTo);
      const link = links.status === "ready" ? links.data.repos.find((r) => r.repo === editing.repo) : undefined;
      const choice = linkRequest(applyTo(editing.draft), link?.origin ?? null);
      if (!choice.ok) throw new Error(choice.error);
      return { repo: editing.repo, request: choice.request };
    },
    reload: useCallback(() => {
      setEdited(null);
      setRevision((r) => r + 1);
    }, []),
  };
}
