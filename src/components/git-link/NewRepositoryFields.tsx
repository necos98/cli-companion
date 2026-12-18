import { useCallback, useId } from "react";
import type { GitFolder } from "../../bindings/GitFolder";
import type { LinkDraft } from "../../lib/gitLink";
import { api } from "../../lib/tauri";
import SegmentedControl from "../git/SegmentedControl";
import { useLoaded } from "../git/useLoaded";
import { selectClass } from "../settings/shared";
import { Input } from "../ui/input";

const VISIBILITIES = [
  { value: "private", label: "Privato" },
  { value: "public", label: "Pubblico" },
] as const;

interface Props {
  folder: GitFolder;
  account: string;
  draft: LinkDraft;
  onChange: (update: (draft: LinkDraft) => LinkDraft) => void;
}

/** Proprietario, nome e visibilità di un repository da creare su GitHub. */
export default function NewRepositoryFields({ folder, account, draft, onChange }: Props) {
  const ownerId = useId();
  const nameId = useId();
  const loaded = useLoaded(
    "proprietari su GitHub",
    useCallback(() => api.gitLinkOwners(folder, account), [folder, account]),
  );
  // Finché le organizzazioni non arrivano, o se non si leggono, resta l'account.
  const owners = loaded.status === "ready" ? loaded.data : [account];
  return (
    <>
      <div className="flex flex-wrap gap-2">
        <div className="min-w-[10rem] flex-1">
          <label htmlFor={ownerId} className="mb-1 block text-xs font-semibold">
            Proprietario
          </label>
          <select
            id={ownerId}
            className={selectClass}
            value={draft.owner ?? account}
            onChange={(e) => {
              const owner = e.target.value;
              onChange((d) => ({ ...d, owner }));
            }}
          >
            {owners.map((owner) => (
              <option key={owner} value={owner}>
                {owner}
              </option>
            ))}
          </select>
        </div>
        <div className="min-w-[10rem] flex-1">
          <label htmlFor={nameId} className="mb-1 block text-xs font-semibold">
            Nome
          </label>
          <Input
            id={nameId}
            value={draft.name}
            onChange={(e) => {
              const name = e.target.value;
              onChange((d) => ({ ...d, name }));
            }}
            spellCheck={false}
            autoComplete="off"
          />
        </div>
      </div>
      {loaded.status === "error" && (
        <p className="text-xs text-destructive">Organizzazioni non lette: {loaded.message}</p>
      )}
      <SegmentedControl
        ariaLabel="Visibilità del repository"
        items={VISIBILITIES}
        value={draft.private ? "private" : "public"}
        onChange={(visibility) => onChange((d) => ({ ...d, private: visibility === "private" }))}
      />
      <p className="text-[11px] text-muted-foreground">
        Nasce vuoto: i file della cartella non vengono pubblicati finché non fai tu un push.
      </p>
    </>
  );
}
