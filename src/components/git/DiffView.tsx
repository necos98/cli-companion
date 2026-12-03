import { useMemo } from "react";
import type { DiffLineKind } from "../../lib/gitDiff";
import { parseDiff } from "../../lib/gitDiff";
import { cn } from "@/lib/utils";

const LINE_CLASS: Record<DiffLineKind, string> = {
  meta: "text-faint",
  hunk: "bg-primary/10 text-primary",
  add: "bg-status-finished/10 text-status-finished",
  del: "bg-destructive/10 text-destructive",
  context: "text-text-secondary",
  note: "italic text-faint",
};

interface DiffViewProps {
  diff: string;
  /** Il backend ha accorciato il diff (troppi byte o righe). */
  truncated: boolean;
}

/**
 * Diff unificato colorato per riga (aggiunte, rimozioni, blocchi). Scorre in orizzontale: le righe
 * non vanno a capo. Il colore non e' l'unico segnale: restano i segni `+` e `-` e le intestazioni `@@`.
 */
export default function DiffView({ diff, truncated }: DiffViewProps) {
  const lines = useMemo(() => parseDiff(diff), [diff]);
  if (lines.length === 0) {
    return <p className="px-1 py-2 text-[11px] text-muted-foreground">Nessuna differenza da mostrare.</p>;
  }
  return (
    <div className="flex min-w-0 flex-col gap-1">
      <pre
        tabIndex={0}
        aria-label="Diff del file"
        className="m-0 overflow-x-auto rounded-md bg-surface py-1 font-mono text-[10.5px] leading-[1.45] focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring"
      >
        {lines.map((line, index) => (
          <div key={index} className={cn("whitespace-pre px-2", LINE_CLASS[line.kind])}>
            {line.text === "" ? " " : line.text}
          </div>
        ))}
      </pre>
      {truncated && (
        <p role="note" className="px-1 text-[11px] text-status-running">
          Diff troncato: il file è molto grande, qui c'è solo l'inizio.
        </p>
      )}
    </div>
  );
}
