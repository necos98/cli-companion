// Informazioni Git per la sidebar e le intestazioni dei pannelli: chip dello
// stato di un workspace e branch di un terminale. Logica pura, testata con
// `node --test`; il layout (colori, troncamenti) sta nei componenti.

import type { GitStatusSummary } from "../bindings/GitStatusSummary.ts";

export type GitChipKind = "branch" | "sync" | "dirty" | "pr";

export interface GitChip {
  kind: GitChipKind;
  /** Testo visibile. */
  text: string;
  /** Tooltip esplicativo. */
  title: string;
  /** Testo per gli screen reader (il testo visibile è fatto di simboli). */
  screenReader: string;
}

/** Cosa mostrare sotto il percorso di un workspace. */
export type GitLine = { kind: "chips"; chips: GitChip[] } | { kind: "not-a-repo" };

/** Branch (o commit, con HEAD staccato) di un checkout, con il tooltip che lo spiega. */
export interface BranchLabel {
  name: string;
  title: string;
}

/** Prefisso dei branch che l'app crea per i task. */
export const TASK_BRANCH_PREFIX = "task/";

export const NOT_A_REPO_TEXT = "non è un repository git";

/** Branch del checkout; con HEAD staccato l'hash breve del commit; senza nulla di leggibile, `null`. */
export function branchLabelOf(status: GitStatusSummary | undefined): BranchLabel | null {
  if (!status?.is_repo) return null;
  if (status.branch !== null) return { name: status.branch, title: `Branch del checkout principale: ${status.branch}` };
  if (status.detached && status.head !== null) {
    return { name: status.head, title: `HEAD staccato al commit ${status.head} (nessun branch)` };
  }
  return null;
}

/** Nome del branch di un task senza il prefisso `task/` (nelle liste strette); gli altri restano interi. */
export function shortBranchName(name: string): string {
  return name.startsWith(TASK_BRANCH_PREFIX) && name.length > TASK_BRANCH_PREFIX.length
    ? name.slice(TASK_BRANCH_PREFIX.length)
    : name;
}

/** Branch di un terminale: quello del worktree del suo task, altrimenti quello del checkout principale. */
export function terminalBranch(
  worktreeBranch: string | null | undefined,
  main: GitStatusSummary | undefined,
): BranchLabel | null {
  if (worktreeBranch) return { name: worktreeBranch, title: `Branch del task: ${worktreeBranch}` };
  return branchLabelOf(main);
}

const plural = (n: number, one: string, many: string): string => `${n} ${n === 1 ? one : many}`;

function syncChip(status: GitStatusSummary): GitChip | null {
  if (status.upstream === null || (status.ahead === 0 && status.behind === 0)) return null;
  const detail = `${status.ahead} avanti, ${status.behind} indietro`;
  return {
    kind: "sync",
    text: `↑${status.ahead} ↓${status.behind}`,
    title: `Rispetto a ${status.upstream}: ${detail}`,
    screenReader: `${detail} rispetto a ${status.upstream}`,
  };
}

function dirtyChip(changed: number, compact: boolean): GitChip {
  const label = plural(changed, "modifica", "modifiche");
  return {
    kind: "dirty",
    text: compact ? "●" : `● ${label}`,
    title: `Modifiche non committate nel checkout principale: ${changed}`,
    screenReader: `${label} non committate`,
  };
}

function pullRequestChip(openPrs: number): GitChip {
  return {
    kind: "pr",
    text: `⇄ ${openPrs} PR`,
    title: `Pull request aperte: ${openPrs}`,
    screenReader: plural(openPrs, "pull request aperta", "pull request aperte"),
  };
}

/**
 * Chip di un workspace: branch, scarto dall'upstream (solo se esiste e non è
 * zero), modifiche e pull request aperte. `openPrs` è `null` quando non si
 * sa (gh assente, non autenticato, nessun remote GitHub): nessun chip e nessun
 * errore. In forma `compact` (riga chiusa) restano il branch e il pallino delle
 * modifiche. Stato non ancora letto: `null` (niente da mostrare).
 */
export function gitLine(
  status: GitStatusSummary | undefined,
  openPrs: number | null | undefined,
  compact: boolean,
): GitLine | null {
  if (!status) return null;
  if (!status.is_repo) return { kind: "not-a-repo" };
  const chips: GitChip[] = [];
  const branch = branchLabelOf(status);
  if (branch) {
    chips.push({
      kind: "branch",
      text: `⎇ ${branch.name}`,
      title: branch.title,
      screenReader: `Branch ${branch.name}`,
    });
  }
  if (!compact) {
    const sync = syncChip(status);
    if (sync) chips.push(sync);
  }
  if (status.changed > 0) chips.push(dirtyChip(status.changed, compact));
  if (!compact && openPrs != null && openPrs > 0) chips.push(pullRequestChip(openPrs));
  return { kind: "chips", chips };
}

/** Branch del worktree del task che gira nel terminale `tabKey` (il suo `session`), se ne ha uno. */
export function worktreeBranchOf(
  tasks: readonly { session: string | null; worktree: { branch: string } | null }[],
  tabKey: string,
): string | null {
  return tasks.find((t) => t.session === tabKey)?.worktree?.branch ?? null;
}

export const sameBranchLabel = (a: BranchLabel | null, b: BranchLabel | null): boolean =>
  a === b || (a !== null && b !== null && a.name === b.name && a.title === b.title);
