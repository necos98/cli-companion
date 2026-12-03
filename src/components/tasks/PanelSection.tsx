import type { ReactNode } from "react";
import { cn } from "@/lib/utils";

/** Chiave delle sezioni del corpo della tab Task: il riepilogo scorre a quella con `data-section` uguale. */
export type PanelSectionKey = "needs-you" | "proposals" | "running" | "queue" | "recent";

interface PanelSectionProps {
  title: string;
  sectionKey?: PanelSectionKey;
  /** Contatore a destra ("2/3", "4"). */
  count?: string | number;
  /** Suggerimento a destra del contatore ("trascina per riordinare"). */
  hint?: string;
  /** Colore del titolo (di default grigio attenuato). */
  titleClassName?: string;
  children: ReactNode;
}

/** Sezione del corpo del pannello: titolo in maiuscolo con contatore, poi le card. */
export default function PanelSection({ title, sectionKey, count, hint, titleClassName, children }: PanelSectionProps) {
  return (
    <section data-section={sectionKey} className="flex min-w-0 flex-col gap-1">
      <div className="flex items-center gap-2 px-1 pb-1">
        <h3 className={cn("text-[11px] font-medium tracking-[0.08em] text-muted-foreground", titleClassName)}>
          {title}
        </h3>
        {count !== undefined && <span className="font-mono text-[11px] text-muted-foreground">{count}</span>}
        {hint && <span className="ml-auto truncate text-[10px] text-faint">{hint}</span>}
      </div>
      {children}
    </section>
  );
}
