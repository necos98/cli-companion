import { memo } from "react";
import { Button } from "../ui/button";
import { Input } from "../ui/input";
import { useStore } from "../../hooks/useStore";
import { sidebarStore } from "./sidebarState";

interface RenameFormProps {
  /** Cosa si rinomina: "Nome workspace", "Nome gruppo". */
  label: string;
  busy: boolean;
  onSave: () => void;
  saveLabel?: string;
  /** Domanda a cui risponde il pulsante di salvataggio (es. unire due gruppi). */
  question?: string;
  maxLength?: number;
}

/** Rinomina inline di un workspace o di un gruppo (al posto della sua riga). */
function RenameForm({ label, busy, onSave, saveLabel = "Salva", question, maxLength }: RenameFormProps) {
  const name = useStore(sidebarStore, (s) => s.editingName);
  return (
    <div className="rounded-[10px] border border-border bg-surface">
      <div className="flex flex-col gap-2 px-2.5 py-2">
        <Input
          value={name}
          onChange={(e) => sidebarStore.setEditingName(e.target.value)}
          placeholder={label}
          aria-label={label}
          maxLength={maxLength}
          autoFocus
          className="h-8 text-[13px]"
        />
        {question && (
          <p role="alert" className="text-xs">
            {question}
          </p>
        )}
        <div className="flex flex-row gap-1.5">
          <Button size="sm" disabled={busy} onClick={onSave}>
            {saveLabel}
          </Button>
          <Button size="sm" variant="secondary" onClick={() => sidebarStore.stopEdit()}>
            Annulla
          </Button>
        </div>
      </div>
    </div>
  );
}

export default memo(RenameForm);
