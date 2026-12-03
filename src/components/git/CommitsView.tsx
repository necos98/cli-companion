import { useCallback, useMemo } from "react";
import type { KeyboardEvent } from "react";
import { GitCommitHorizontal } from "lucide-react";
import type { GitBranchList } from "../../bindings/GitBranchList";
import type { GitCommit } from "../../bindings/GitCommit";
import type { GitLogFilter } from "../../bindings/GitLogFilter";
import { filterFromValue, filterValue, groupBranches, logFilterOptions } from "../../lib/gitBranches";
import { commitsMatching } from "../../lib/gitLogPages";
import { computeGraph } from "../../lib/gitGraph";
import { attributeCommitsToTasks, scopeOfFilter } from "../../lib/gitTaskLinks";
import { Input } from "../ui/input";
import { selectClass } from "../settings/shared";
import { cn } from "@/lib/utils";
import CommitList from "./CommitList";
import GitNotice, { GitLoading } from "./GitNotice";
import type { Loaded } from "./useLoaded";
import { useGitLog } from "./useGitLog";
import type { TaskLookup } from "./useTaskLookup";

interface CommitsViewProps {
  workspaceId: string;
  repo: string;
  /** Cambia per rileggere la storia (pulsante "Aggiorna"). */
  reloadKey: number;
  /** Branch del repository: riempiono il filtro. Finche' non arrivano il filtro ha solo "Tutti". */
  branches: Loaded<GitBranchList>;
  filter: GitLogFilter;
  onFilterChange: (filter: GitLogFilter) => void;
  query: string;
  onQueryChange: (query: string) => void;
  selectedHash: string | null;
  /** Un commit scelto, con l'id del task del branch `task/*` su cui sta (se c'e'). */
  onSelect: (commit: GitCommit, taskId: string | null) => void;
  onRetry: () => void;
  lookup: TaskLookup;
  now: number;
}

const CONTROL = "h-7 text-[11px]";

/** Sotto-vista Commit: filtro per branch, ricerca nel messaggio e storia a scorrimento infinito con il grafo. */
export default function CommitsView({
  workspaceId,
  repo,
  reloadKey,
  branches,
  filter,
  onFilterChange,
  query,
  onQueryChange,
  selectedHash,
  onSelect,
  onRetry,
  lookup,
  now,
}: CommitsViewProps) {
  const log = useGitLog(workspaceId, repo, filterValue(filter), reloadKey);
  const searching = query.trim() !== "";

  const filterOptions = useMemo(
    () =>
      logFilterOptions(
        branches.status === "ready"
          ? groupBranches(branches.data.branches, branches.data.base_branch)
          : groupBranches([], null),
        filter,
      ),
    [branches, filter],
  );
  const visible = useMemo(() => commitsMatching(log.commits, query), [log.commits, query]);
  // Con la ricerca le righe nascoste spezzerebbero le linee: senza grafo la lista resta leggibile.
  const graph = useMemo(() => (searching ? null : computeGraph(log.commits)), [log.commits, searching]);
  const scope = useMemo(
    () => scopeOfFilter(filter, branches.status === "ready" ? branches.data.branches : null),
    [filter, branches],
  );
  const owners = useMemo(() => attributeCommitsToTasks(log.commits, scope), [log.commits, scope]);
  const { taskById, bots } = lookup;

  const taskOf = useCallback(
    (hash: string) => {
      const id = owners.get(hash);
      return id === undefined ? undefined : taskById.get(id);
    },
    [owners, taskById],
  );
  const select = useCallback(
    (commit: GitCommit) => onSelect(commit, owners.get(commit.hash) ?? null),
    [onSelect, owners],
  );

  const onSearchKeyDown = (e: KeyboardEvent<HTMLInputElement>) => {
    // Esc svuota la ricerca prima di restringere il pannello.
    if (e.key === "Escape" && query !== "") {
      e.preventDefault();
      onQueryChange("");
    }
  };

  const loadMoreFailed = log.status === "ready" && log.error !== null;
  // Un "Aggiorna" fallito non toglie la lista gia' letta: si dice solo che non e' aggiornata.
  const refreshFailed = log.status === "error" && log.commits.length > 0;
  const showLoadMoreButton = log.hasMore && !log.loadingMore && (searching || loadMoreFailed);

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="flex flex-shrink-0 gap-1.5 px-2 py-1.5">
        <select
          aria-label="Filtra per branch"
          value={filterValue(filter)}
          onChange={(e) => onFilterChange(filterFromValue(e.target.value))}
          className={cn(selectClass, CONTROL, "min-w-0 flex-1")}
        >
          {filterOptions.map((o) => (
            <option key={o.value} value={o.value}>
              {o.label}
            </option>
          ))}
        </select>
        <Input
          type="search"
          aria-label="Cerca nei commit caricati"
          placeholder="Cerca…"
          value={query}
          onChange={(e) => onQueryChange(e.target.value)}
          onKeyDown={onSearchKeyDown}
          className={cn(CONTROL, "w-[104px] flex-shrink-0 px-2")}
        />
      </div>

      {log.status === "loading" && log.commits.length === 0 && <GitLoading label="Caricamento della storia…" />}
      {log.status === "error" && log.commits.length === 0 && (
        <GitNotice
          error
          title="Impossibile leggere la storia"
          detail={log.error ?? undefined}
          action={{ label: "Riprova", onClick: onRetry }}
        />
      )}
      {log.status === "ready" && log.commits.length === 0 && (
        <GitNotice icon={GitCommitHorizontal} title="Nessun commit" detail="Questo branch non ha ancora commit." />
      )}
      {searching && log.commits.length > 0 && visible.length === 0 && (
        <GitNotice
          title={`Nessun commit contiene «${query.trim()}»`}
          detail={`La ricerca copre i ${log.commits.length} commit caricati.`}
        />
      )}

      {visible.length > 0 && (
        <CommitList
          commits={visible}
          graph={graph}
          selectedHash={selectedHash}
          taskOf={taskOf}
          bots={bots}
          now={now}
          // Con la ricerca attiva le righe possono essere poche anche con molta storia: caricare da soli
          // le pagine una dopo l'altra leggerebbe tutto. Resta il pulsante "Carica altri commit".
          hasMore={log.hasMore && log.error === null && !searching}
          onLoadMore={log.loadMore}
          onSelect={select}
          ariaLabel="Storia dei commit"
        />
      )}

      {log.loadingMore && <GitLoading label="Altri commit…" />}
      {refreshFailed && (
        <p role="alert" className="flex-shrink-0 break-words px-2.5 py-1.5 text-[11px] text-destructive">
          Impossibile aggiornare la storia: {log.error}
        </p>
      )}
      {loadMoreFailed && (
        <p role="alert" className="flex-shrink-0 break-words px-2.5 py-1.5 text-[11px] text-destructive">
          Impossibile caricare altri commit: {log.error}
        </p>
      )}
      {showLoadMoreButton && (
        <button
          type="button"
          onClick={log.loadMore}
          className="mx-2 mb-2 flex-shrink-0 rounded-md border border-border-strong py-1 text-xs text-foreground transition-colors hover:bg-surface-2 focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring"
        >
          {loadMoreFailed ? "Riprova" : "Carica altri commit"}
        </button>
      )}
    </div>
  );
}
