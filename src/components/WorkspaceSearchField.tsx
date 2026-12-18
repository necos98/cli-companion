import { useRef } from "react";
import type { KeyboardEvent } from "react";
import { Search, X } from "lucide-react";
import { cn } from "../lib/utils";

interface WorkspaceSearchFieldProps {
  value: string;
  onChange: (value: string) => void;
  /** Invio: apre il primo workspace mostrato. */
  onSubmit: () => void;
  className?: string;
}

/**
 * Campo "Cerca workspace" della sidebar e della Home: filtra per nome, cartella, utente git o
 * gruppo mentre si scrive, Invio apre il primo risultato, Esc (o la ×) svuota il campo. Lo stato lo tiene chi lo usa.
 */
export default function WorkspaceSearchField({ value, onChange, onSubmit, className }: WorkspaceSearchFieldProps) {
  const inputRef = useRef<HTMLInputElement>(null);

  const onKeyDown = (e: KeyboardEvent<HTMLInputElement>) => {
    if (e.key === "Enter") {
      e.preventDefault();
      onSubmit();
    } else if (e.key === "Escape" && value) {
      // Esc svuota il campo; a campo vuoto lo lascia a chi sta sopra (es. un dialogo).
      e.preventDefault();
      e.stopPropagation();
      onChange("");
    }
  };

  const clear = () => {
    onChange("");
    inputRef.current?.focus();
  };

  return (
    <div role="search" className={cn("relative flex items-center", className)}>
      <Search className="pointer-events-none absolute left-2.5 h-3.5 w-3.5 text-faint" aria-hidden="true" />
      <input
        ref={inputRef}
        type="text"
        value={value}
        onChange={(e) => onChange(e.target.value)}
        onKeyDown={onKeyDown}
        placeholder="Cerca workspace…"
        aria-label="Cerca workspace"
        autoComplete="off"
        spellCheck={false}
        className="h-7 w-full rounded-[7px] border bg-pane-area pl-8 pr-7 text-[12.5px] text-foreground transition-colors placeholder:text-faint hover:border-border-strong focus-visible:border-border-strong focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring"
      />
      {value && (
        <button
          type="button"
          onClick={clear}
          title="Cancella la ricerca"
          aria-label="Cancella la ricerca"
          className="absolute right-1 grid h-5 w-5 place-items-center rounded-[5px] text-muted-foreground transition-colors hover:bg-surface-2 hover:text-foreground focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring"
        >
          <X className="h-3 w-3" aria-hidden="true" />
        </button>
      )}
    </div>
  );
}
