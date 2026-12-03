import type { TaskSummary } from "../../lib/taskSummary";
import type { PanelSectionKey } from "./PanelSection";

interface TaskSummaryBarProps {
  summary: TaskSummary;
  /** Sezioni presenti nel corpo: un contatore senza sezione non e' cliccabile. */
  available: ReadonlySet<PanelSectionKey>;
  onJump: (section: PanelSectionKey) => void;
}

interface Counter {
  section: PanelSectionKey;
  label: string;
  value: number;
  /** Limite mostrato accanto al valore ("/3"). */
  max?: number | null;
  valueClassName: string;
}

/** I quattro contatori in cima alla tab Task: in corso, in coda, proposte, fatti oggi. Ognuno scorre alla sua sezione. */
export default function TaskSummaryBar({ summary, available, onJump }: TaskSummaryBarProps) {
  const counters: Counter[] = [
    {
      section: "running",
      label: "in corso",
      value: summary.running,
      max: summary.maxParallel,
      valueClassName: "text-status-running",
    },
    { section: "queue", label: "in coda", value: summary.queued, valueClassName: "text-foreground" },
    { section: "proposals", label: "proposte", value: summary.proposals, valueClassName: "text-primary" },
    { section: "recent", label: "fatti oggi", value: summary.doneToday, valueClassName: "text-status-finished" },
  ];
  return (
    <div role="group" aria-label="Riepilogo" className="grid flex-shrink-0 grid-cols-4 gap-1.5">
      {counters.map((c) => (
        <button
          key={c.section}
          type="button"
          disabled={!available.has(c.section)}
          onClick={() => onJump(c.section)}
          title={`Vai a: ${c.label}`}
          className="flex min-w-0 flex-col items-center rounded-lg border bg-surface px-1 py-1.5 transition-colors hover:bg-surface-2 focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring disabled:pointer-events-none disabled:opacity-60"
        >
          <span className={`font-mono text-base font-semibold leading-tight ${c.valueClassName}`}>
            {c.value}
            {c.max != null && <span className="text-[10px] font-normal text-faint">/{c.max}</span>}
          </span>
          <span className="max-w-full truncate text-[10px] text-muted-foreground">{c.label}</span>
        </button>
      ))}
    </div>
  );
}
