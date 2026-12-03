import { memo } from "react";
import { GitMerge, GitPullRequestClosed } from "lucide-react";
import type { GitPullRequest } from "../../bindings/GitPullRequest";
import { formatRelative } from "../../lib/board";
import { openablePrUrl, settledAt } from "../../lib/gitPullRequests";
import { openExternal } from "../../lib/openExternal";

interface PullRequestRowProps {
  pr: GitPullRequest;
  now: number;
}

/** Riga compatta di una pull request unita o chiusa: un clic la apre su GitHub. */
function PullRequestRow({ pr, now }: PullRequestRowProps) {
  const merged = pr.state === "merged";
  const url = openablePrUrl(pr.url);
  const Icon = merged ? GitMerge : GitPullRequestClosed;
  const content = (
    <>
      <Icon
        className={merged ? "h-3.5 w-3.5 flex-shrink-0 text-violet-400" : "h-3.5 w-3.5 flex-shrink-0 text-destructive"}
        aria-hidden="true"
      />
      <span className="sr-only">{merged ? "Unita: " : "Chiusa: "}</span>
      <span className="flex-shrink-0 font-mono text-[11px] text-faint">#{pr.number}</span>
      <span className="min-w-0 flex-1 truncate text-xs text-foreground">{pr.title}</span>
      <span className="flex-shrink-0 text-[10.5px] text-muted-foreground">{formatRelative(settledAt(pr), now)}</span>
    </>
  );
  const classes = "flex w-full min-w-0 items-center gap-2 rounded-md px-1.5 py-1.5 text-left";
  return (
    <li>
      {url ? (
        <button
          type="button"
          onClick={() => openExternal(url)}
          title={`Apri #${pr.number} su GitHub\n${pr.head} → ${pr.base}`}
          className={`${classes} hover:bg-surface-2 focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring`}
        >
          {content}
        </button>
      ) : (
        <div className={classes}>{content}</div>
      )}
    </li>
  );
}

export default memo(PullRequestRow);
