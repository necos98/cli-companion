import { useMemo, useState } from "react";
import { Loader2, Pause, Sparkles } from "lucide-react";
import { api } from "../../lib/tauri";
import type { BoardView, Proposal } from "../../lib/board";
import { ReviewBadge } from "./ReviewBadges";
import { SpecE2eBadge } from "./E2eBadges";
import { isReview, proposalHeading } from "../../lib/review";
import {
  acceptLabel,
  acceptStandbyLabel,
  allTaskIds,
  decisionTaskIds,
  reconcileProposalSelection,
  selectedTaskIds,
  toggleProposalTask,
} from "../../lib/proposalSelection";
import { specExcerpt } from "../../lib/taskPanel";
import type { TaskAgents } from "../../lib/taskAgent";
import { cn } from "../../lib/utils";
import ProposalSpecMeta from "./ProposalSpecMeta";
import ProposalSpecToggle from "./ProposalSpecToggle";
import ProposalTaskRow from "./ProposalTaskRow";

/**
 * Props della card per le proposte di task da una sessione o dal reviewer:
 * titoli, estratto della specifica, dipendenze, agente, modello e Scarta / Accetta / Accetta in stand-by
 * (i task entrano ma non partono finche' l'utente non li rilascia). Con piu' task
 * ognuno ha la sua checkbox: si accetta solo la parte scelta (le dipendenze interne seguono la selezione).
 * La card chiama `api.proposalDecide` e passa a `onBoard` la board restituita;
 * se la validazione fallisce (es. id nel frattempo occupato) mostra l'errore.
 */
export interface ProposalCardProps {
  workspaceId: string;
  proposal: Proposal;
  /** Board corrente: serve a mostrare i titoli delle dipendenze già in coda. */
  board: BoardView;
  /** Agenti del workspace: nome dell'agente proposto per ogni task. */
  agents: TaskAgents;
  onBoard: (board: BoardView) => void;
  /** Apre il Tasks Manager, dove le specifiche si leggono per intero (assente: nel Manager stesso). */
  onOpenAll?: () => void;
  showFullSpecs?: boolean;
  /** Colonna stretta (Bacheca): specifiche chiuse, da aprire per intero sul posto, e pulsanti che vanno a capo. */
  compact?: boolean;
}

/** In una colonna stretta il pulsante non scende sotto il suo testo: se non c'è posto va a capo. */
const COMPACT_BUTTON = "min-w-fit whitespace-nowrap px-2";

/** Scarta, accetta, o accetta in stand-by. */
type Decision = "discard" | "accept" | "standby";

export default function ProposalCard({
  workspaceId,
  proposal,
  board,
  agents,
  onBoard,
  onOpenAll,
  showFullSpecs,
  compact,
}: ProposalCardProps) {
  const [pending, setPending] = useState<Decision | null>(null);
  const [error, setError] = useState<string | null>(null);
  const specs = proposal.tasks;
  const heading = useMemo(() => proposalHeading(proposal, board.tasks), [proposal, board.tasks]);
  const single = specs.length === 1 ? specs[0] : null;
  const excerpt = single ? (showFullSpecs ? single.task : specExcerpt(single.task)) : "";
  const [selected, setSelected] = useState(() => allTaskIds(specs));
  // L'Intake puo' modificare la proposta aperta (stesso id, task sostituiti): la selezione la segue.
  const [selectionSpecs, setSelectionSpecs] = useState(specs);
  if (selectionSpecs !== specs) {
    setSelectionSpecs(specs);
    setSelected(reconcileProposalSelection(selectionSpecs, specs, selected));
  }
  const chosen = useMemo(() => selectedTaskIds(specs, selected), [specs, selected]);

  const decide = async (decision: Decision) => {
    const accept = decision !== "discard";
    setError(null);
    setPending(decision);
    try {
      const taskIds = accept ? decisionTaskIds(specs, selected) : undefined;
      onBoard(await api.proposalDecide(workspaceId, proposal.id, accept, taskIds, decision === "standby"));
    } catch (e) {
      setError(String(e));
      setPending(null);
    }
  };

  return (
    <article
      aria-label={heading.title}
      className="flex min-w-0 flex-col gap-2 rounded-[10px] border border-primary/45 bg-primary/5 p-3"
    >
      <div className="flex items-center gap-1.5 text-[11px] font-medium tracking-[0.04em] text-primary">
        <Sparkles className="h-3 w-3 flex-shrink-0" aria-hidden="true" />
        <span className="uppercase">{heading.title}</span>
      </div>
      {heading.origin && (
        <p className="min-w-0 break-words text-[11px] text-muted-foreground">
          Review: <span className="text-text-secondary">{heading.origin}</span>
        </p>
      )}

      {single ? (
        <>
          <div className="break-words text-sm font-semibold">
            {single.title}
            {isReview(single) && <ReviewBadge className="ml-2 align-middle text-[10px]" />}
            <SpecE2eBadge spec={single} className="ml-2 align-middle text-[10px]" />
          </div>
          {excerpt && compact && <ProposalSpecToggle spec={single} />}
          {excerpt && !compact && (
            <p
              className={`${showFullSpecs ? "whitespace-pre-wrap" : "line-clamp-3"} break-words text-xs leading-normal text-text-secondary`}
            >
              {excerpt}
            </p>
          )}
          <ProposalSpecMeta spec={single} board={board} agents={agents} siblings={specs} />
        </>
      ) : (
        <>
          <div className="text-sm font-semibold">{specs.length} task</div>
          <ul className="flex min-w-0 flex-col gap-2">
            {specs.map((spec) => (
              <ProposalTaskRow
                key={spec.id}
                spec={spec}
                siblings={specs}
                board={board}
                agents={agents}
                checked={selected.has(spec.id)}
                disabled={pending !== null}
                onToggle={(checked) => setSelected((prev) => toggleProposalTask(specs, prev, spec.id, checked))}
                onOpenAll={onOpenAll}
                showFullSpec={showFullSpecs || compact}
              />
            ))}
          </ul>
        </>
      )}

      {error && (
        <p role="alert" className="break-words text-[11px] text-destructive">
          {error}
        </p>
      )}

      <div className={cn("mt-0.5 flex gap-2", compact && "flex-wrap")}>
        <button
          type="button"
          disabled={pending !== null}
          onClick={() => void decide("discard")}
          className={cn(
            "flex h-8 flex-1 items-center justify-center gap-1.5 rounded-md border border-border-strong text-xs text-text-secondary transition-colors hover:bg-surface-2 hover:text-foreground focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring disabled:pointer-events-none disabled:opacity-50",
            compact && COMPACT_BUTTON,
          )}
        >
          {pending === "discard" && (
            <Loader2 className="h-3 w-3 animate-spin motion-reduce:animate-none" aria-hidden="true" />
          )}
          {single ? "Scarta" : "Scarta tutto"}
        </button>
        <button
          type="button"
          disabled={pending !== null || chosen.length === 0}
          onClick={() => void decide("accept")}
          className={cn(
            "flex h-8 flex-1 items-center justify-center gap-1.5 rounded-md bg-primary text-xs font-semibold text-primary-foreground transition-colors hover:bg-primary/90 focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring disabled:pointer-events-none disabled:opacity-50",
            compact && COMPACT_BUTTON,
          )}
        >
          {pending === "accept" && (
            <Loader2 className="h-3 w-3 animate-spin motion-reduce:animate-none" aria-hidden="true" />
          )}
          {acceptLabel(chosen.length, specs.length)}
        </button>
      </div>
      <button
        type="button"
        disabled={pending !== null || chosen.length === 0}
        title="I task entrano da fare ma non partono finché non li rilasci"
        onClick={() => void decide("standby")}
        className={cn(
          "flex h-7 items-center justify-center gap-1.5 rounded-md border border-dashed border-border-strong text-xs text-text-secondary transition-colors hover:bg-surface-2 hover:text-foreground focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring disabled:pointer-events-none disabled:opacity-50",
          compact && "h-auto min-h-7 px-2 py-1",
        )}
      >
        {pending === "standby" ? (
          <Loader2 className="h-3 w-3 animate-spin motion-reduce:animate-none" aria-hidden="true" />
        ) : (
          <Pause className="h-3 w-3" aria-hidden="true" />
        )}
        {acceptStandbyLabel(chosen.length, specs.length)}
      </button>
    </article>
  );
}
