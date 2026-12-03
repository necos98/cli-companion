// Aggiornamento dello stato Git dei workspace visibili (`gitStore`): lettura
// dal backend senza chiamate sovrapposte, solo per i workspace che la sidebar
// mostra. I tempi (ogni quanto, quando) li decide `hooks/useGitSync.ts`.

import { api } from "../lib/tauri";
import { report } from "../lib/errors";
import { PULL_REQUESTS_POLL_MS, createCoalescedRunner, dueIds } from "../lib/gitRefresh";
import { gitStore } from "../stores/git";
import { visibleWorkspaces, workspacesStore } from "../stores/workspaces";

/** Il repository di cui si legge lo stato: la root del workspace. */
const ROOT_REPO = ".";

const isVisible = (id: string): boolean => visibleWorkspaces(workspacesStore.getState()).some((w) => w.id === id);

/** Istante dell'ultima lettura delle pull request, per workspace. */
const pullRequestsReadAt: Record<string, number> = {};

/** Workspace la cui prossima lettura delle pull request salta la cache del backend (pulsante "Aggiorna"). */
const forcedPullRequests = new Set<string>();

// Se il workspace è stato archiviato o rimosso mentre la chiamata era in corso,
// il risultato non serve più e non si memorizza.
async function loadStatus(id: string): Promise<void> {
  try {
    const status = await api.gitStatusSummary(id, ROOT_REPO);
    if (isVisible(id)) gitStore.setStatus(id, status);
  } catch (e) {
    report("stato git del workspace", e);
  }
}

async function loadOpenPullRequests(id: string): Promise<void> {
  pullRequestsReadAt[id] = Date.now();
  const refresh = forcedPullRequests.delete(id);
  try {
    const result = await api.gitPullRequests(id, ROOT_REPO, "open", refresh);
    // `gh` assente, non autenticato o nessun remote GitHub: nessun conteggio e nessun errore.
    if (isVisible(id)) gitStore.setOpenPrs(id, result.status === "ok" ? result.pull_requests.length : null);
  } catch (e) {
    report("pull request aperte del workspace", e);
  }
}

const requestStatus = createCoalescedRunner(loadStatus);
const requestOpenPullRequests = createCoalescedRunner(loadOpenPullRequests);

/** Rilegge lo stato del checkout di un workspace (es. dopo un `board-update`). Archiviato o rimosso: niente. */
export function refreshGitStatus(id: string): void {
  if (isVisible(id)) void requestStatus(id);
}

/** Rilegge subito, senza la cache del backend, le pull request aperte di un workspace. Archiviato o rimosso: niente. */
export function refreshOpenPullRequests(id: string): void {
  if (!isVisible(id)) return;
  forcedPullRequests.add(id);
  void requestOpenPullRequests(id);
}

/**
 * Giro di aggiornamento: stato di tutti i workspace visibili, pull request di
 * quelli il cui dato è scaduto. Toglie dallo store quelli non più visibili.
 */
export function refreshVisibleGit(now: number = Date.now()): void {
  const ids = visibleWorkspaces(workspacesStore.getState()).map((w) => w.id);
  const visible = new Set(ids);
  gitStore.retain(visible);
  for (const id of Object.keys(pullRequestsReadAt)) {
    if (!visible.has(id)) delete pullRequestsReadAt[id];
  }
  for (const id of ids) void requestStatus(id);
  for (const id of dueIds(ids, pullRequestsReadAt, now, PULL_REQUESTS_POLL_MS)) {
    void requestOpenPullRequests(id);
  }
}
