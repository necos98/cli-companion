import { useState } from "react";
import { ChevronDown, ChevronRight } from "lucide-react";
import type { TaskSpec } from "../../lib/board";
import { specExcerpt } from "../../lib/taskPanel";

/** Specifica di una proposta con un solo task: estratto di 3 righe, da aprire per intero e richiudere sul posto. */
export default function ProposalSpecToggle({ spec }: { spec: TaskSpec }) {
  const [expanded, setExpanded] = useState(false);
  const Chevron = expanded ? ChevronDown : ChevronRight;
  const label = expanded ? "Nascondi la specifica" : "Mostra la specifica";
  return (
    <>
      <button
        type="button"
        aria-expanded={expanded}
        aria-label={`${label} di ${spec.title}`}
        onClick={() => setExpanded((v) => !v)}
        className="flex items-center gap-1 self-start rounded text-[11px] text-muted-foreground hover:text-foreground focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring"
      >
        <Chevron className="h-3.5 w-3.5 flex-shrink-0" aria-hidden="true" />
        {label}
      </button>
      <p
        className={`${expanded ? "whitespace-pre-wrap" : "line-clamp-3"} break-words text-xs leading-normal text-text-secondary`}
      >
        {expanded ? spec.task : specExcerpt(spec.task)}
      </p>
    </>
  );
}
