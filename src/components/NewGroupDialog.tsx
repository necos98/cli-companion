import { useId, useState } from "react";
import type { FormEvent } from "react";
import { closeNewGroup } from "../app/actions/settings";
import { setWorkspacesGroup } from "../app/actions/workspaceGroups";
import { useStore } from "../hooks/useStore";
import {
  chosenForGroup,
  cleanGroupName,
  existingGroupName,
  groupKey,
  groupKeyOf,
  MAX_GROUP_NAME_LENGTH,
} from "../lib/workspaceGroups";
import type { GroupChoices } from "../lib/workspaceGroups";
import { uiStore } from "../stores/ui";
import { visibleWorkspaces, workspaceById, workspacesStore } from "../stores/workspaces";
import { Button } from "./ui/button";
import {
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  DIALOG_COMPACT,
} from "./ui/dialog";
import { Input } from "./ui/input";

/** Nome e workspace del gruppo nuovo. Si smonta alla chiusura: ogni apertura riparte da capo. */
function NewGroupForm({ workspaceId }: { workspaceId: string }) {
  const id = useId();
  const workspaces = useStore(workspacesStore, visibleWorkspaces);
  // Archiviati compresi: anche il nome di un gruppo di soli archiviati è già preso.
  const all = useStore(workspacesStore, (s) => s.list);
  const [name, setName] = useState("");
  // Il workspace da cui si è aperto il dialogo è già scelto, comunque si chiami.
  const [choices, setChoices] = useState<GroupChoices>({ [workspaceId]: true });
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const chosen = new Set(chosenForGroup(workspaces, name, choices).map((ws) => ws.id));
  const joined = existingGroupName(all, name);

  const save = async (e: FormEvent) => {
    e.preventDefault();
    setError(null);
    setSaving(true);
    try {
      await setWorkspacesGroup([...chosen], cleanGroupName(name));
      closeNewGroup();
    } catch (err) {
      setError(String(err));
      setSaving(false);
    }
  };

  return (
    <form onSubmit={(e) => void save(e)} className="contents">
      <DialogBody className="gap-3">
        <label htmlFor={`${id}-name`} className="text-xs font-medium">
          Nome del gruppo
        </label>
        <Input
          id={`${id}-name`}
          value={name}
          onChange={(e) => setName(e.target.value)}
          maxLength={MAX_GROUP_NAME_LENGTH}
          aria-describedby={joined === null ? undefined : `${id}-joined`}
          autoComplete="off"
          autoFocus
        />
        {joined !== null && (
          <p id={`${id}-joined`} className="text-xs text-muted-foreground">
            Il gruppo {joined} esiste già: i workspace scelti si aggiungono ai suoi.
          </p>
        )}

        <fieldset className="m-0 min-w-0 border-0 p-0">
          <legend className="mb-1.5 p-0 text-xs font-medium">Workspace da includere ({chosen.size})</legend>
          <div className="flex max-h-[40vh] flex-col overflow-y-auto rounded-md border p-1">
            {workspaces.map((ws) => {
              const group = groupKeyOf(ws);
              return (
                <label
                  key={ws.id}
                  className="flex items-center gap-2 rounded px-2 py-1.5 text-[13px] hover:bg-surface-2"
                >
                  <input
                    type="checkbox"
                    checked={chosen.has(ws.id)}
                    onChange={(e) => setChoices({ ...choices, [ws.id]: e.target.checked })}
                  />
                  <span className="min-w-0 flex-1 truncate">{ws.name}</span>
                  {group !== null && group !== groupKey(name) && (
                    <span className="max-w-[45%] truncate text-[11px] text-faint">ora in {ws.group}</span>
                  )}
                </label>
              );
            })}
          </div>
        </fieldset>

        {error && (
          <p role="alert" className="text-xs text-destructive">
            {error}
          </p>
        )}
      </DialogBody>

      <DialogFooter>
        <Button type="button" variant="outline" onClick={closeNewGroup}>
          Annulla
        </Button>
        <Button type="submit" disabled={saving || cleanGroupName(name) === "" || chosen.size === 0}>
          {saving ? "Salvataggio…" : joined === null ? "Crea gruppo" : "Aggiungi al gruppo"}
        </Button>
      </DialogFooter>
    </form>
  );
}

/** "Nuovo gruppo…" dal menu ⋯ di un workspace: nome e workspace da includere. */
export default function NewGroupDialog() {
  const id = useStore(uiStore, (s) => s.newGroupWorkspaceId);
  const exists = useStore(workspacesStore, (s) => id !== null && workspaceById(s, id) !== undefined);
  if (id === null || !exists) return null;
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) closeNewGroup();
      }}
    >
      <DialogContent className={DIALOG_COMPACT}>
        <DialogHeader>
          <DialogTitle>Nuovo gruppo</DialogTitle>
        </DialogHeader>
        <NewGroupForm key={id} workspaceId={id} />
      </DialogContent>
    </Dialog>
  );
}
