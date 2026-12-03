import { Loader2 } from "lucide-react";
import type { LucideIcon } from "lucide-react";
import { cn } from "@/lib/utils";

interface GitNoticeProps {
  icon?: LucideIcon;
  title: string;
  detail?: string;
  /** Comando da eseguire, in monospazio. */
  command?: string;
  /** Un errore va annunciato subito (`alert`); il resto e' informativo (`status`). */
  error?: boolean;
  action?: { label: string; onClick: () => void };
}

/** Stato vuoto, avviso o errore di una sotto-vista: titolo, spiegazione, eventuale comando e azione. */
export default function GitNotice({ icon: Icon, title, detail, command, error = false, action }: GitNoticeProps) {
  return (
    <div
      role={error ? "alert" : "status"}
      className="flex flex-col items-center gap-1.5 px-4 py-6 text-center text-xs text-muted-foreground"
    >
      {Icon && <Icon className={cn("h-5 w-5", error ? "text-destructive" : "text-faint")} aria-hidden="true" />}
      <p className={cn("font-medium", error ? "text-destructive" : "text-foreground")}>{title}</p>
      {detail && <p className="max-w-full break-words">{detail}</p>}
      {command && (
        <code className="max-w-full break-all rounded bg-surface-2 px-1.5 py-0.5 font-mono text-[11px] text-foreground">
          {command}
        </code>
      )}
      {action && (
        <button
          type="button"
          onClick={action.onClick}
          className="mt-1 rounded-md border border-border-strong px-2.5 py-1 text-xs text-foreground transition-colors hover:bg-surface-2 focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring"
        >
          {action.label}
        </button>
      )}
    </div>
  );
}

/** Caricamento in corso, annunciato agli screen reader. */
export function GitLoading({ label = "Caricamento…" }: { label?: string }) {
  return (
    <p role="status" className="flex items-center justify-center gap-2 px-4 py-6 text-xs text-muted-foreground">
      <Loader2 className="h-3.5 w-3.5 animate-spin motion-reduce:animate-none" aria-hidden="true" />
      {label}
    </p>
  );
}
