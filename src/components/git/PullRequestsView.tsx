import { useMemo } from "react";
import { GitPullRequest } from "lucide-react";
import type { DeliveryMode } from "../../bindings/DeliveryMode";
import type { GitPullRequestFilter } from "../../bindings/GitPullRequestFilter";
import { PR_FILTERS, emptyNotice, splitPullRequests, unavailableNotice } from "../../lib/gitPullRequests";
import PanelSection from "../tasks/PanelSection";
import GitNotice, { GitLoading } from "./GitNotice";
import PullRequestCard from "./PullRequestCard";
import PullRequestRow from "./PullRequestRow";
import SegmentedControl from "./SegmentedControl";
import { usePullRequests } from "./usePullRequests";
import type { TaskLookup } from "./useTaskLookup";

interface PullRequestsViewProps {
  workspaceId: string;
  repo: string;
  /** Cambia per rileggere le pull request senza la cache (pulsante "Aggiorna"). */
  reloadKey: number;
  filter: GitPullRequestFilter;
  onFilterChange: (filter: GitPullRequestFilter) => void;
  /** Modalita' di consegna del workspace: con `local_merge` le pull request non ci sono per scelta. */
  delivery: DeliveryMode | undefined;
  lookup: TaskLookup;
  now: number;
  onOpenManager: (taskId: string) => void;
  onRetry: () => void;
}

const FILTER_ITEMS = PR_FILTERS.map(({ value, label }) => ({ value, label }));

/** Sotto-vista PR: filtro, card per le aperte e righe compatte per le altre; avvisi per `gh` e per le liste vuote. */
export default function PullRequestsView({
  workspaceId,
  repo,
  reloadKey,
  filter,
  onFilterChange,
  delivery,
  lookup,
  now,
  onOpenManager,
  onRetry,
}: PullRequestsViewProps) {
  // La lettura parte solo qui: `gh` e' lento e chi guarda i commit non lo aspetta.
  const result = usePullRequests(workspaceId, repo, filter, reloadKey);
  const split = useMemo(
    () =>
      result.status === "ready" && result.data.status === "ok" ? splitPullRequests(result.data.pull_requests) : null,
    [result],
  );

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="flex-shrink-0 px-2 py-1.5">
        <SegmentedControl
          ariaLabel="Filtra le pull request"
          items={FILTER_ITEMS}
          value={filter}
          onChange={onFilterChange}
          compact
        />
      </div>
      <Body
        result={result}
        split={split}
        filter={filter}
        delivery={delivery}
        lookup={lookup}
        now={now}
        onOpenManager={onOpenManager}
        onRetry={onRetry}
      />
    </div>
  );
}

interface BodyProps extends Pick<
  PullRequestsViewProps,
  "filter" | "delivery" | "lookup" | "now" | "onOpenManager" | "onRetry"
> {
  result: ReturnType<typeof usePullRequests>;
  split: ReturnType<typeof splitPullRequests> | null;
}

function Body({ result, split, filter, delivery, lookup, now, onOpenManager, onRetry }: BodyProps) {
  if (result.status === "loading") return <GitLoading label="Caricamento delle pull request…" />;
  if (result.status === "error") {
    return (
      <GitNotice
        error
        title="Impossibile leggere le pull request"
        detail={result.message}
        action={{ label: "Riprova", onClick: onRetry }}
      />
    );
  }
  if (result.data.status !== "ok") return <GitNotice icon={GitPullRequest} {...unavailableNotice(result.data)} />;
  if (!split || (split.open.length === 0 && split.others.length === 0)) {
    return <GitNotice icon={GitPullRequest} {...emptyNotice(filter, delivery)} />;
  }
  const { open, others } = split;
  return (
    <div className="flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto px-2 pb-2">
      {open.length > 0 && (
        <ul className="m-0 flex list-none flex-col gap-2 p-0" aria-label="Pull request aperte">
          {open.map((pr) => (
            <PullRequestCard
              key={pr.number}
              pr={pr}
              task={pr.task_id === null ? undefined : lookup.taskById.get(pr.task_id)}
              bots={lookup.bots}
              onOpenManager={onOpenManager}
            />
          ))}
        </ul>
      )}
      {others.length > 0 && (
        <PanelSection title={open.length > 0 ? "RECENTI" : "PULL REQUEST"} count={others.length}>
          <ul className="m-0 flex list-none flex-col p-0">
            {others.map((pr) => (
              <PullRequestRow key={pr.number} pr={pr} now={now} />
            ))}
          </ul>
        </PanelSection>
      )}
    </div>
  );
}
