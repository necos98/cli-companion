import type { DropPosition } from "../../lib/workspaceOrder";
import { cn } from "../../lib/utils";

/** Barra che mostra dove finisce la riga trascinata: sopra o sotto quella che la contiene (`relative`). */
export default function DropLine({ drop }: { drop: DropPosition | null }) {
  if (drop !== "before" && drop !== "after") return null;
  return (
    <span
      aria-hidden
      className={cn(
        "pointer-events-none absolute left-1 right-1 h-0.5 rounded bg-foreground",
        drop === "before" ? "-top-[1px]" : "-bottom-[1px]",
      )}
    />
  );
}
