import { useState } from "react";
import { ChevronDown, ChevronRight } from "lucide-react";
import type { BoardView, TaskSpec } from "../../lib/board";
import { isReview } from "../../lib/review";
import { specExcerpt } from "../../lib/taskPanel";
import type { TaskAgents } from "../../lib/taskAgent";
import { ReviewBadge } from "./ReviewBadges";
import { SpecE2eBadge } from "./E2eBadges";
import ProposalSpecMeta from "./ProposalSpecMeta";

/** Lunghezza dell'estratto della specifica quando la riga si espande. */
const EXPANDED_EXCERPT_MAX = 420;

interface ProposalTaskRowProps {
  spec: TaskSpec;
  /** Gli altri task della proposta (titoli delle dipendenze). */
  siblings: TaskSpec[];
  board: BoardView;
  agents: TaskAgents;
  checked: boolean;
  disabled: boolean;
  onToggle: (checked: boolean) => void;
  /** Apre il Tasks Manager, dove la proposta si legge per intero. */
  onOpenAll?: () => void;
  showFullSpec?: boolean;
}

/** Un task di una proposta: checkbox per accettarlo, titolo, meta e ▸ per leggerne l'estratto in linea. */
export default function ProposalTaskRow({
  spec,
  siblings,
  board,
  agents,
  checked,
  disabled,
  onToggle,
  onOpenAll,
  showFullSpec,
}: ProposalTaskRowProps) {
  const [expanded, setExpanded] = useState(false);
  const Chevron = expanded ? ChevronDown : ChevronRight;
  const excerpt = showFullSpec ? spec.task : specExcerpt(spec.task, EXPANDED_EXCERPT_MAX);
  return (
    <li className="flex min-w-0 flex-col gap-1">
      <div className="flex min-w-0 items-start gap-2">
        <input
          type="checkbox"
          checked={checked}
          disabled={disabled}
          onChange={(e) => onToggle(e.target.checked)}
          aria-label={`Accetta ${spec.title}`}
          className="mt-0.5 h-3.5 w-3.5 flex-shrink-0 accent-primary focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring"
        />
        <div className="flex min-w-0 flex-1 flex-col gap-0.5">
          <span className="break-words text-xs font-medium">
            {spec.title}
            {isReview(spec) && <ReviewBadge className="ml-1.5 align-middle text-[10px]" />}
            <SpecE2eBadge spec={spec} className="ml-1.5 align-middle text-[10px]" />
          </span>
          <ProposalSpecMeta spec={spec} board={board} agents={agents} siblings={siblings} />
        </div>
        <button
          type="button"
          aria-expanded={expanded}
          aria-label={`${expanded ? "Nascondi" : "Mostra"} la specifica di ${spec.title}`}
          onClick={() => setExpanded((v) => !v)}
          className="flex h-5 w-5 flex-shrink-0 items-center justify-center rounded text-muted-foreground hover:bg-surface-2 hover:text-foreground focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring"
        >
          <Chevron className="h-3.5 w-3.5" aria-hidden="true" />
        </button>
      </div>
      {expanded && (
        <p className="ml-[22px] whitespace-pre-wrap break-words rounded-md bg-base px-2 py-1.5 text-[11px] leading-normal text-text-secondary">
          {excerpt || "Nessuna specifica."}
          {onOpenAll && (
            <>
              {" "}
              <button
                type="button"
                onClick={onOpenAll}
                className="text-primary hover:underline focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring"
              >
                apri tutto
              </button>
            </>
          )}
        </p>
      )}
    </li>
  );
}
