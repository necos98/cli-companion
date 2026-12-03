import { useId, useState } from "react";
import { Check, ChevronDown, ChevronRight } from "lucide-react";
import type { DeliveryMode, Task } from "../../lib/board";
import { openExternal } from "../../lib/openExternal";
import { deliveryOutcome } from "../../lib/taskSummary";
import type { RecentDone } from "../../lib/taskSummary";

interface PanelRecentProps {
  recent: RecentDone;
  /** Modalita' di consegna del workspace: da lei dipende come si chiama l'esito di un commit. */
  mode: DeliveryMode | undefined;
  onOpen: (taskId: string) => void;
}

const CHIP = "ml-auto flex-shrink-0 rounded px-1.5 py-px text-[10px] font-medium";

/** Esito della consegna: "unito" / "PR #n" (link se c'e' l'indirizzo), niente se il report non ne ha. */
function OutcomeChip({ task, mode }: { task: Task; mode: DeliveryMode | undefined }) {
  const outcome = deliveryOutcome(task, mode);
  if (!outcome) return null;
  if (!outcome.url)
    return <span className={`${CHIP} bg-status-finished/15 text-status-finished`}>{outcome.label}</span>;
  const url = outcome.url;
  return (
    <button
      type="button"
      onClick={() => openExternal(url)}
      title={`Apri ${outcome.label} nel browser`}
      className={`${CHIP} bg-primary/15 text-primary hover:underline focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring`}
    >
      {outcome.label}
    </button>
  );
}

/** "Fatti di recente": comprimibile, con gli ultimi task fatti e l'esito della loro consegna. */
export default function PanelRecent({ recent, mode, onOpen }: PanelRecentProps) {
  const [open, setOpen] = useState(true);
  const listId = useId();
  const Chevron = open ? ChevronDown : ChevronRight;
  return (
    <section data-section="recent" className="flex min-w-0 flex-col gap-1">
      <button
        type="button"
        aria-expanded={open}
        aria-controls={listId}
        onClick={() => setOpen((v) => !v)}
        className="flex items-center gap-2 rounded px-1 pb-1 text-left focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring"
      >
        <h3 className="text-[11px] font-medium tracking-[0.08em] text-muted-foreground">FATTI DI RECENTE</h3>
        <span className="font-mono text-[11px] text-muted-foreground">{recent.total}</span>
        <Chevron className="ml-auto h-3 w-3 text-faint" aria-hidden="true" />
      </button>
      {open && (
        <ul id={listId} className="flex min-w-0 flex-col">
          {recent.items.map((task) => (
            <li key={task.id} className="flex min-w-0 items-center gap-2 rounded-md px-1.5 py-1.5 hover:bg-surface-2">
              <Check className="h-3 w-3 flex-shrink-0 text-status-finished" aria-hidden="true" />
              <button
                type="button"
                onClick={() => onOpen(task.id)}
                title={task.title}
                className="min-w-0 truncate rounded text-left text-[13px] text-text-secondary focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring"
              >
                {task.title}
              </button>
              <OutcomeChip task={task} mode={mode} />
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
