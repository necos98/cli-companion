import { useCallback, useMemo, useState } from "react";
import { FolderGit2, GitCommitHorizontal } from "lucide-react";
import type { GitCommit } from "../../bindings/GitCommit";
import type { GitLogFilter } from "../../bindings/GitLogFilter";
import type { GitPullRequestFilter } from "../../bindings/GitPullRequestFilter";
import type { Workspace } from "../../lib/tauri";
import { refreshOpenPullRequests } from "../../app/git";
import { useStore } from "../../hooks/useStore";
import { ALL_BRANCHES_FILTER } from "../../lib/gitBranches";
import { DEFAULT_PR_FILTER } from "../../lib/gitPullRequests";
import { ROOT_REPO, repoOptions } from "../../lib/taskForm";
import type { PanelWidthMode } from "../../lib/taskPanelView";
import { boardsStore } from "../../stores/boards";
import { gitStore, openPullRequestsOf } from "../../stores/git";
import { cn } from "@/lib/utils";
import { usePanelNow } from "../tasks/usePanelNow";
import { useWorkspaceRepos } from "../tasks/useWorkspaceRepos";
import BranchesView from "./BranchesView";
import CommitDetail from "./CommitDetail";
import CommitsView from "./CommitsView";
import GitNotice from "./GitNotice";
import GitToolbar from "./GitToolbar";
import type { GitView } from "./GitToolbar";
import PullRequestsView from "./PullRequestsView";
import { useGitBranches } from "./useGitBranches";
import { useRepoCheck } from "./useRepoCheck";
import { useTaskLookup } from "./useTaskLookup";

export interface GitTabProps {
  workspace: Workspace;
  /** Il pannello e' in modalita' larga: con la sotto-vista Commit mostra il dettaglio a destra. */
  wide: boolean;
  setWidth: (mode: PanelWidthMode) => void;
  onOpenManager: (taskId?: string) => void;
  onFocusTab: (tabId: string) => void;
}

interface SelectedCommit {
  commit: GitCommit;
  taskId: string | null;
}

/** Larghezza della colonna della lista quando a destra c'e' il dettaglio. */
const LIST_COLUMN = "w-[260px] flex-shrink-0 border-r";

/**
 * Tab Git del pannello del workspace (sola lettura): storia con grafo, branch (anche quelli degli
 * agenti) e pull request. Un clic su un commit allarga il pannello e ne mostra il dettaglio.
 */
export default function GitTab({ workspace, wide, setWidth, onOpenManager, onFocusTab }: GitTabProps) {
  const workspaceId = workspace.id;
  const detected = useWorkspaceRepos(workspaceId);
  const tasks = useStore(boardsStore, (s) => s.boards[workspaceId]?.tasks);
  const delivery = useStore(boardsStore, (s) => s.boards[workspaceId]?.delivery.mode);
  const lookup = useTaskLookup(workspaceId);
  const now = usePanelNow(true);

  const repos = useMemo(() => {
    const options = repoOptions(tasks ?? [], detected);
    return options.length > 0 ? options : [ROOT_REPO];
  }, [tasks, detected]);
  const [repoChoice, setRepoChoice] = useState(ROOT_REPO);
  const repo = repos.includes(repoChoice) ? repoChoice : repos[0];

  const [view, setView] = useState<GitView>("commits");
  const [filter, setFilter] = useState<GitLogFilter>(ALL_BRANCHES_FILTER);
  const [query, setQuery] = useState("");
  const [prFilter, setPrFilter] = useState<GitPullRequestFilter>(DEFAULT_PR_FILTER);
  const [selected, setSelected] = useState<SelectedCommit | null>(null);
  const [reloadKey, setReloadKey] = useState(0);

  // Filtro, ricerca e commit scelto valgono per un repository: se cambia (anche perche' sparisce dall'elenco) si riparte.
  const [stateRepo, setStateRepo] = useState(repo);
  if (stateRepo !== repo) {
    setStateRepo(repo);
    setFilter(ALL_BRANCHES_FILTER);
    setQuery("");
    setSelected(null);
  }

  const repoCheck = useRepoCheck(workspaceId, repo, reloadKey);
  const branches = useGitBranches(workspaceId, repo, reloadKey);
  const rootOpenPrs = useStore(gitStore, (s) => openPullRequestsOf(s, workspaceId));

  const refresh = useCallback(() => {
    setReloadKey((n) => n + 1);
    // La vista PR con le aperte rilegge da sola (e aggiorna il conteggio): non serve una seconda chiamata a `gh`.
    if (repo === ROOT_REPO && !(view === "prs" && prFilter === "open")) refreshOpenPullRequests(workspaceId);
  }, [repo, view, prFilter, workspaceId]);

  const selectCommit = useCallback(
    (commit: GitCommit, taskId: string | null) => {
      setSelected({ commit, taskId });
      setWidth("wide");
    },
    [setWidth],
  );

  const showBranchCommits = useCallback((branchName: string) => {
    setFilter({ kind: "branch", name: branchName });
    setQuery("");
    setView("commits");
  }, []);

  const openTask = useCallback((taskId: string) => onOpenManager(taskId), [onOpenManager]);

  // Finche' non si sa se e' un repository le sotto-viste si mostrano comunque: hanno i loro caricamenti ed errori.
  const showViews = repoCheck.kind === "repo" || repoCheck.kind === "unknown";
  const showDetail = wide && view === "commits" && showViews;

  return (
    <div className="flex min-h-0 flex-1">
      <div className={cn("flex min-h-0 min-w-0 flex-col", showDetail ? LIST_COLUMN : "flex-1")}>
        <GitToolbar
          repos={repos}
          repo={repo}
          onRepoChange={setRepoChoice}
          view={view}
          onViewChange={setView}
          openPullRequests={repo === ROOT_REPO ? rootOpenPrs : null}
          onRefresh={refresh}
        />
        {repoCheck.kind === "not-repo" && (
          <GitNotice
            icon={FolderGit2}
            title="Non è un repository git"
            detail="In questa cartella non c'è un repository: la storia non è disponibile."
          />
        )}
        {repoCheck.kind === "error" && (
          <GitNotice
            error
            title="Impossibile leggere il repository"
            detail={repoCheck.message}
            action={{ label: "Riprova", onClick: refresh }}
          />
        )}
        {showViews && view === "commits" && (
          <CommitsView
            workspaceId={workspaceId}
            repo={repo}
            reloadKey={reloadKey}
            branches={branches}
            filter={filter}
            onFilterChange={setFilter}
            query={query}
            onQueryChange={setQuery}
            selectedHash={selected?.commit.hash ?? null}
            onSelect={selectCommit}
            onRetry={refresh}
            lookup={lookup}
            now={now}
          />
        )}
        {showViews && view === "branches" && (
          <BranchesView
            branches={branches}
            lookup={lookup}
            onShowCommits={showBranchCommits}
            onFocusTab={onFocusTab}
            onRetry={refresh}
          />
        )}
        {showViews && view === "prs" && (
          <PullRequestsView
            workspaceId={workspaceId}
            repo={repo}
            reloadKey={reloadKey}
            filter={prFilter}
            onFilterChange={setPrFilter}
            delivery={delivery}
            lookup={lookup}
            now={now}
            onOpenManager={openTask}
            onRetry={refresh}
          />
        )}
      </div>
      {showDetail &&
        (selected ? (
          <CommitDetail
            key={`${repo}:${selected.commit.hash}`}
            workspaceId={workspaceId}
            repo={repo}
            commit={selected.commit}
            taskId={selected.taskId}
            task={selected.taskId === null ? undefined : lookup.taskById.get(selected.taskId)}
            bots={lookup.bots}
            onOpenManager={openTask}
          />
        ) : (
          <div className="flex min-w-0 flex-1 items-center justify-center">
            <GitNotice
              icon={GitCommitHorizontal}
              title="Nessun commit scelto"
              detail="Scegli un commit dalla lista per vederne messaggio, file e diff."
            />
          </div>
        ))}
    </div>
  );
}
