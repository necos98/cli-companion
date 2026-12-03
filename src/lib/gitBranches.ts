// Sotto-vista Branch e filtro della storia: raggruppamento dei branch e voci
// del selettore. Funzioni pure a zero dipendenze, testate con `node --test`.

import type { GitBranch } from "../bindings/GitBranch.ts";
import type { GitLogFilter } from "../bindings/GitLogFilter.ts";
import { shortBranchName } from "./gitInfo.ts";

export interface BranchGroups {
  /** Locali che non sono dei task: main, develop, i branch dell'utente. */
  main: GitBranch[];
  /** Locali `task/*`. */
  agents: GitBranch[];
  remotes: GitBranch[];
}

const byRecency = (a: GitBranch, b: GitBranch): number =>
  b.last_commit_date - a.last_commit_date || a.name.localeCompare(b.name);

/** Branch di base per primo, poi quello su cui e' il checkout, poi i piu' recenti. */
function byMainOrder(base: string | null): (a: GitBranch, b: GitBranch) => number {
  const rank = (b: GitBranch): number => (b.name === base ? 0 : b.is_head ? 1 : 2);
  return (a, b) => rank(a) - rank(b) || byRecency(a, b);
}

/** Divide i branch nei tre gruppi della sotto-vista, ciascuno gia' ordinato. */
export function groupBranches(branches: readonly GitBranch[], base: string | null): BranchGroups {
  const local = branches.filter((b) => !b.is_remote);
  return {
    main: local.filter((b) => b.task_id === null).sort(byMainOrder(base)),
    agents: local.filter((b) => b.task_id !== null).sort(byRecency),
    remotes: branches.filter((b) => b.is_remote).sort(byRecency),
  };
}

export interface LogFilterOption {
  /** Valore stabile per il selettore: `all` o il nome del branch. */
  value: string;
  label: string;
  filter: GitLogFilter;
}

export const ALL_BRANCHES_VALUE = "";
export const ALL_BRANCHES_LABEL = "Tutti i branch";
export const ALL_BRANCHES_FILTER: GitLogFilter = { kind: "all" };

/** Il valore del selettore per un filtro. */
export const filterValue = (filter: GitLogFilter): string => (filter.kind === "all" ? ALL_BRANCHES_VALUE : filter.name);

/** Filtro da un valore del selettore. */
export const filterFromValue = (value: string): GitLogFilter =>
  value === ALL_BRANCHES_VALUE ? ALL_BRANCHES_FILTER : { kind: "branch", name: value };

/**
 * Voci del filtro per branch: tutti, poi principali, agenti e remoti. Il filtro
 * attivo c'e' sempre (un branch sparito resta visibile finche' non lo si cambia).
 */
export function logFilterOptions(groups: BranchGroups, active: GitLogFilter): LogFilterOption[] {
  const named = (b: GitBranch, label: string): LogFilterOption => ({
    value: b.name,
    label,
    filter: { kind: "branch", name: b.name },
  });
  const options: LogFilterOption[] = [
    { value: ALL_BRANCHES_VALUE, label: ALL_BRANCHES_LABEL, filter: ALL_BRANCHES_FILTER },
    ...groups.main.map((b) => named(b, b.name)),
    ...groups.agents.map((b) => named(b, shortBranchName(b.name))),
    ...groups.remotes.map((b) => named(b, b.name)),
  ];
  if (active.kind === "branch" && !options.some((o) => o.value === active.name)) {
    options.push({ value: active.name, label: active.name, filter: active });
  }
  return options;
}

/** "↑2 ↓1": commit del branch non nella base e viceversa; `null` se non calcolabili o entrambi zero. */
export function aheadBehindLabel(branch: Pick<GitBranch, "ahead" | "behind">): string | null {
  const parts: string[] = [];
  if (branch.ahead !== null && branch.ahead > 0) parts.push(`↑${branch.ahead}`);
  if (branch.behind !== null && branch.behind > 0) parts.push(`↓${branch.behind}`);
  return parts.length > 0 ? parts.join(" ") : null;
}
