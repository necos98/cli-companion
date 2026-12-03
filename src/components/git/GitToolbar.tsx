import { RefreshCw } from "lucide-react";
import { ROOT_REPO } from "../../lib/taskForm";
import { selectClass } from "../settings/shared";
import PanelHeaderButton from "../tasks/PanelHeaderButton";
import SegmentedControl from "./SegmentedControl";
import type { SegmentItem } from "./SegmentedControl";

export type GitView = "commits" | "branches" | "prs";

interface GitToolbarProps {
  /** Repository del workspace; il selettore compare solo se sono piu' di uno. */
  repos: readonly string[];
  repo: string;
  onRepoChange: (repo: string) => void;
  view: GitView;
  onViewChange: (view: GitView) => void;
  /** Pull request aperte (la root): numero accanto a "PR"; `null` se non si sa. */
  openPullRequests: number | null;
  onRefresh: () => void;
}

const repoLabel = (repo: string): string => (repo === ROOT_REPO ? "Root del workspace" : repo);

/** Barra della tab Git: repository (se piu' di uno), sotto-vista Commit | Branch | PR e pulsante "Aggiorna". */
export default function GitToolbar({
  repos,
  repo,
  onRepoChange,
  view,
  onViewChange,
  openPullRequests,
  onRefresh,
}: GitToolbarProps) {
  const items: SegmentItem<GitView>[] = [
    { value: "commits", label: "Commit" },
    { value: "branches", label: "Branch" },
    {
      value: "prs",
      label: "PR",
      count: openPullRequests,
      countLabel: openPullRequests === null ? undefined : `${openPullRequests} aperte`,
    },
  ];
  return (
    <div className="flex flex-shrink-0 flex-col gap-1.5 border-b px-2 py-1.5">
      {repos.length > 1 && (
        <select
          aria-label="Repository"
          value={repo}
          onChange={(e) => onRepoChange(e.target.value)}
          className={`${selectClass} h-7 w-full text-[11px]`}
        >
          {repos.map((r) => (
            <option key={r} value={r}>
              {repoLabel(r)}
            </option>
          ))}
        </select>
      )}
      <div className="flex items-center gap-1.5">
        <SegmentedControl
          ariaLabel="Sezione Git"
          items={items}
          value={view}
          onChange={onViewChange}
          className="flex-1"
        />
        <PanelHeaderButton
          icon={RefreshCw}
          label="Aggiorna"
          title="Aggiorna commit, branch e pull request"
          onClick={onRefresh}
        />
      </div>
    </div>
  );
}
