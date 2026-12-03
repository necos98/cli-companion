// Collegamento commit e branch → task. I branch dei task si chiamano
// `task/<id>`: da qui si risale al task (e al suo bot) senza chiedere nulla al
// backend. Funzioni pure a zero dipendenze, testate con `node --test`.

import type { GitBranch } from "../bindings/GitBranch.ts";
import type { GitCommit } from "../bindings/GitCommit.ts";
import type { GitLogFilter } from "../bindings/GitLogFilter.ts";
import type { GitRef } from "../bindings/GitRef.ts";
import { TASK_BRANCH_PREFIX } from "./gitInfo.ts";

/** Id del task di un riferimento (`task/<id>` o `origin/task/<id>`); `null` per gli altri e per i tag. */
export function taskIdOfRef(ref: Pick<GitRef, "name" | "kind">): string | null {
  let name = ref.name;
  if (ref.kind === "remote") {
    const slash = name.indexOf("/");
    if (slash === -1) return null;
    name = name.slice(slash + 1);
  } else if (ref.kind !== "branch") {
    return null;
  }
  return name.startsWith(TASK_BRANCH_PREFIX) && name.length > TASK_BRANCH_PREFIX.length
    ? name.slice(TASK_BRANCH_PREFIX.length)
    : null;
}

const isBranchRef = (ref: GitRef): boolean => ref.kind === "branch" || ref.kind === "remote";

/** Id del task del primo riferimento `task/*` del commit. */
export function taskIdOfCommitRefs(commit: Pick<GitCommit, "refs">): string | null {
  for (const ref of commit.refs) {
    const id = taskIdOfRef(ref);
    if (id !== null) return id;
  }
  return null;
}

/**
 * Storia filtrata su un branch (`git log <branch>`): la punta della base non c'e' e i commit della
 * base sotto il punto di fork non hanno riferimenti. Il limite si ricava dallo scarto del branch.
 */
export interface BranchScope {
  /** Nome corto del branch filtrato, locale o remoto (`task/x`, `origin/main`). */
  branch: string;
  /** Commit del branch non presenti nel branch base; `null` se ignoto. */
  ahead: number | null;
}

/**
 * Limite dell'attribuzione per il filtro della storia: nessuno con tutti i branch (la base ha i suoi
 * riferimenti), lo scarto del branch filtrato altrimenti (`null` finche' i branch non sono letti).
 */
export function scopeOfFilter(filter: GitLogFilter, branches: readonly GitBranch[] | null): BranchScope | undefined {
  if (filter.kind === "all") return undefined;
  const branch = branches?.find((b) => b.name === filter.name);
  return { branch: filter.name, ahead: branch?.ahead ?? null };
}

const hasRefNamed = (commit: GitCommit, name: string): boolean =>
  commit.refs.some((r) => isBranchRef(r) && r.name === name);

/**
 * Commit che nella storia filtrata sono certamente della base: sul primo genitore dalla punta del
 * branch, quelli oltre i primi `ahead` (i commit fuori dalla base sono un prefisso di quel
 * cammino, lungo al piu' `ahead`; lo scarto conta anche i commit di altri branch non di base uniti
 * nel branch, che allargano il limite di altrettanti). Scarto ignoto o punta assente: niente si
 * dimostra fuori dalla base, quindi e' base tutto tranne la punta stessa.
 */
function baseHistoryOfScope(
  commits: readonly GitCommit[],
  byHash: ReadonlyMap<string, GitCommit>,
  scope: BranchScope,
): Set<string> {
  const tip = commits.find((c) => hasRefNamed(c, scope.branch));
  if (tip === undefined) return new Set(commits.map((c) => c.hash));
  const base = new Set<string>();
  let own = scope.ahead ?? 1;
  for (let at: GitCommit | undefined = tip; at !== undefined && !base.has(at.hash); at = byHash.get(at.parents[0])) {
    if (own > 0) own--;
    else base.add(at.hash);
  }
  return base;
}

/**
 * Task di ogni commit del branch di un task, per hash. Dalla punta del branch
 * (il commit con il riferimento `task/<id>`) si scende sul primo genitore
 * finche' non si arriva alla storia degli altri branch (main e simili) o alla punta
 * di un altro task: quella non e' sua. La punta e' sempre del task, anche se un branch di base la
 * raggiunge (branch gia' unito in fast-forward). Un commit con piu' branch task
 * va al primo in elenco; i commit senza riferimenti sopra di loro non hanno task.
 * Con `scope` (storia filtrata su un branch) la storia della base si delimita con lo scarto.
 */
export function attributeCommitsToTasks(commits: readonly GitCommit[], scope?: BranchScope): Map<string, string> {
  const byHash = new Map(commits.map((c) => [c.hash, c]));
  const shared = scope === undefined ? new Set<string>() : baseHistoryOfScope(commits, byHash, scope);
  for (const commit of commits) {
    if (!commit.refs.some((r) => isBranchRef(r) && taskIdOfRef(r) === null)) continue;
    for (
      let at: GitCommit | undefined = commit;
      at !== undefined && !shared.has(at.hash);
      at = byHash.get(at.parents[0])
    ) {
      shared.add(at.hash);
    }
  }

  const owner = new Map<string, string>();
  for (const tip of commits) {
    const taskId = taskIdOfCommitRefs(tip);
    if (taskId === null || owner.has(tip.hash)) continue;
    owner.set(tip.hash, taskId);
    for (let next = byHash.get(tip.parents[0]); next !== undefined; next = byHash.get(next.parents[0])) {
      if (shared.has(next.hash) || owner.has(next.hash) || taskIdOfCommitRefs(next) !== null) break;
      owner.set(next.hash, taskId);
    }
  }
  return owner;
}
