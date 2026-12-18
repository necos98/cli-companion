import { useEffect, useRef } from "react";
import type { ReactNode } from "react";
import { cn } from "../../../lib/utils";

/** Elenco che scorre al suo interno: riceve il focus, così si scorre anche da tastiera. */
export const scrollListClass =
  "mt-1 divide-y overflow-y-auto rounded-md border px-3 focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring";

/** Riquadro comparso dopo un'azione: riceve il focus, così chi usa la tastiera continua da lì. */
export function Panel({ title, children }: { title: string; children: ReactNode }) {
  const heading = useRef<HTMLHeadingElement>(null);
  useEffect(() => heading.current?.focus(), []);
  return (
    <section aria-label={title} className="mt-5 rounded-lg border bg-card px-4 pb-4">
      <h3
        ref={heading}
        tabIndex={-1}
        className="rounded pt-3.5 text-[14px] font-semibold focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring"
      >
        {title}
      </h3>
      {children}
    </section>
  );
}

/** Elenco di testi brevi; senza voci non si mostra. */
export function TextList({ label, items, tone }: { label: string; items: readonly string[]; tone?: "attention" }) {
  if (items.length === 0) return null;
  return (
    <div className="mt-3 text-[12px]">
      <p className={cn("font-medium", tone === "attention" && "text-status-attention")}>{label}</p>
      <ul className="mt-1 flex list-disc flex-col gap-0.5 pl-4 text-muted-foreground">
        {items.map((item, index) => (
          <li key={index} className="break-words">
            {item}
          </li>
        ))}
      </ul>
    </div>
  );
}

/** Nomi in fila, per ciò che basta elencare. */
export function Names({ label, names }: { label: string; names: readonly string[] }) {
  return (
    <p className="mt-2 text-[12px] text-muted-foreground">
      <span className="font-medium text-foreground">
        {label} ({names.length})
      </span>
      {names.length > 0 && `: ${names.join(", ")}`}
    </p>
  );
}
