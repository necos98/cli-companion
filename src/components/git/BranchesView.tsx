import { useMemo } from "react";
import { GitBranch } from "lucide-react";
import type { GitBranch as Branch } from "../../bindings/GitBranch";
import type { GitBranchList } from "../../bindings/GitBranchList";
import { groupBranches } from "../../lib/gitBranches";
import PanelSection from "../tasks/PanelSection";
import BranchRow from "./BranchRow";
import GitNotice, { GitLoading } from "./GitNotice";
import type { Loaded } from "./useLoaded";
import type { TaskLookup } from "./useTaskLookup";

interface BranchesViewProps {
  branches: Loaded<GitBranchList>;
  lookup: TaskLookup;
  /** Un clic su un branch passa ai commit, filtrati su di lui. */
  onShowCommits: (branchName: string) => void;
  onFocusTab: (tabId: string) => void;
  onRetry: () => void;
}

interface GroupProps extends Pick<BranchesViewProps, "lookup" | "onShowCommits" | "onFocusTab"> {
  title: string;
  branches: readonly Branch[];
}

function Group({ title, branches, lookup, onShowCommits, onFocusTab }: GroupProps) {
  if (branches.length === 0) return null;
  return (
    <PanelSection title={title} count={branches.length}>
      <ul className="m-0 flex list-none flex-col p-0">
        {branches.map((branch) => (
          <BranchRow
            key={branch.name}
            branch={branch}
            task={branch.task_id === null ? undefined : lookup.taskById.get(branch.task_id)}
            bots={lookup.bots}
            onShowCommits={onShowCommits}
            onFocusTab={onFocusTab}
          />
        ))}
      </ul>
    </PanelSection>
  );
}

/** Sotto-vista Branch: principali, degli agenti (`task/*`) e remoti. */
export default function BranchesView({ branches, lookup, onShowCommits, onFocusTab, onRetry }: BranchesViewProps) {
  const groups = useMemo(
    () => (branches.status === "ready" ? groupBranches(branches.data.branches, branches.data.base_branch) : null),
    [branches],
  );

  if (branches.status === "loading") return <GitLoading label="Caricamento dei branch…" />;
  if (branches.status === "error") {
    return (
      <GitNotice
        error
        title="Impossibile leggere i branch"
        detail={branches.message}
        action={{ label: "Riprova", onClick: onRetry }}
      />
    );
  }
  if (!groups || (groups.main.length === 0 && groups.agents.length === 0 && groups.remotes.length === 0)) {
    return <GitNotice icon={GitBranch} title="Nessun branch" detail="Il repository non ha ancora branch." />;
  }
  const shared = { lookup, onShowCommits, onFocusTab };
  return (
    <div className="flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto px-2 py-2">
      <Group title="PRINCIPALI" branches={groups.main} {...shared} />
      <Group title="DEGLI AGENTI" branches={groups.agents} {...shared} />
      <Group title="REMOTI" branches={groups.remotes} {...shared} />
    </div>
  );
}
