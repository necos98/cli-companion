// Collegamento del repository di un workspace a uno remoto: verifica dell'indirizzo, collegamento, annullamento.

import type { GitFolder } from "../../bindings/GitFolder";
import type { GitLinkRequest } from "../../bindings/GitLinkRequest";
import { report } from "../../lib/errors";
import { isWarning, linkedText, needsAddressCheck, withAddressCheck } from "../../lib/gitLink";
import type { LinkDraft } from "../../lib/gitLink";
import { noticeStore } from "../../lib/notices";
import { api } from "../../lib/tauri";
import { refreshGitStatus, refreshOpenPullRequests } from "../git";
import { refreshIdentities } from "../gitIdentities";

/**
 * Controlla l'indirizzo scritto, se non si è già fatto, e cerca l'account che vi accede. Risponde con la modifica da
 * applicare alla bozza di adesso, che nel frattempo può essere cambiata.
 */
export async function checkAddress(folder: GitFolder, draft: LinkDraft): Promise<(current: LinkDraft) => LinkDraft> {
  if (!needsAddressCheck(draft)) return (current) => current;
  const address = draft.address.trim();
  const check = await api.gitLinkCheckAddress(folder, address);
  return (current) => withAddressCheck(current, address, check);
}

/** Collega il repository e rilegge ciò che dipende da `origin`: utente git (e filtri), stato, pull request. */
export async function connectRepository(workspaceId: string, repo: string, request: GitLinkRequest): Promise<void> {
  const { origin, notices } = await api.gitLinkConnect(workspaceId, repo, request);
  refreshIdentities(workspaceId);
  refreshGitStatus(workspaceId);
  refreshOpenPullRequests(workspaceId);
  const level = isWarning(notices) ? "warning" : "success";
  noticeStore.push({ key: `git-link:${workspaceId}:${repo}`, level, text: linkedText(origin, notices) });
}

/** Ferma il collegamento in corso: il suo esito arriva a chi l'ha avviato. */
export function cancelConnect(workspaceId: string, repo: string): void {
  api.gitLinkCancel(workspaceId, repo).catch((e) => report("annullamento del collegamento", e, { notify: true }));
}
