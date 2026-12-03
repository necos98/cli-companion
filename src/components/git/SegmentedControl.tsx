import { cn } from "@/lib/utils";

export interface SegmentItem<T extends string> {
  value: T;
  label: string;
  /** Numero accanto all'etichetta; assente = nessuno. */
  count?: number | null;
  /** Testo per gli screen reader del numero (es. "1 aperta"). */
  countLabel?: string;
}

interface SegmentedControlProps<T extends string> {
  ariaLabel: string;
  items: readonly SegmentItem<T>[];
  value: T;
  onChange: (value: T) => void;
  /** Versione piccola, per i filtri sotto la barra principale. */
  compact?: boolean;
  className?: string;
}

/** Scelta di una voce fra poche, a pulsanti affiancati (`aria-pressed`): Tab li raggiunge, Invio o Spazio scelgono. */
export default function SegmentedControl<T extends string>({
  ariaLabel,
  items,
  value,
  onChange,
  compact = false,
  className,
}: SegmentedControlProps<T>) {
  return (
    <div
      role="group"
      aria-label={ariaLabel}
      className={cn("flex min-w-0 gap-0.5 rounded-md bg-surface p-0.5", className)}
    >
      {items.map((item) => {
        const active = item.value === value;
        return (
          <button
            key={item.value}
            type="button"
            aria-pressed={active}
            onClick={() => onChange(item.value)}
            className={cn(
              "flex min-w-0 flex-1 items-center justify-center gap-1 rounded px-2 transition-colors focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring",
              compact ? "h-5 text-[10.5px]" : "h-6 text-xs",
              active ? "bg-surface-2 font-medium text-foreground" : "text-muted-foreground hover:text-foreground",
            )}
          >
            <span className="truncate">{item.label}</span>
            {item.count != null && item.count > 0 && (
              <span aria-label={item.countLabel} className="font-mono text-[10px] text-primary">
                {item.count}
              </span>
            )}
          </button>
        );
      })}
    </div>
  );
}
