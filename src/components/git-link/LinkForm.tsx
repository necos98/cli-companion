import { useCallback } from "react";
import type { GitFolder } from "../../bindings/GitFolder";
import { replacement, replacementKey } from "../../lib/gitLink";
import type { LinkDraft, LinkMode } from "../../lib/gitLink";
import { api } from "../../lib/tauri";
import SegmentedControl from "../git/SegmentedControl";
import { useLoaded } from "../git/useLoaded";
import AddressFields from "./AddressFields";
import GitHubFields from "./GitHubFields";

const MODES: readonly { value: LinkMode; label: string }[] = [
  { value: "address", label: "Indirizzo" },
  { value: "pick", label: "Scegli da GitHub" },
  { value: "create", label: "Crea su GitHub" },
];

interface Props {
  folder: GitFolder;
  /** Indirizzo attuale di `origin`, se c'è: cambiarlo chiede conferma. */
  origin: string | null;
  draft: LinkDraft;
  onChange: (update: (draft: LinkDraft) => LinkDraft) => void;
  disabled: boolean;
}

/** Il modulo con cui si indica il repository a cui collegare una cartella. L'invio spetta a chi lo contiene. */
export default function LinkForm({ folder, origin, draft, onChange, disabled }: Props) {
  const accounts = useLoaded(
    "account di GitHub CLI",
    useCallback(() => api.gitLinkAccounts(folder), [folder]),
  );
  const change = replacement(draft, origin);
  return (
    <fieldset disabled={disabled} className="flex min-w-0 flex-col gap-2.5 disabled:opacity-60">
      <SegmentedControl
        ariaLabel="Come indicare il repository"
        items={MODES}
        value={draft.mode}
        onChange={(mode) => onChange((d) => ({ ...d, mode }))}
      />
      {draft.mode === "address" ? (
        <AddressFields folder={folder} accounts={accounts} draft={draft} onChange={onChange} />
      ) : (
        <GitHubFields folder={folder} accounts={accounts} draft={draft} onChange={onChange} />
      )}
      {change && (
        <label className="flex cursor-pointer items-start gap-2 rounded-md border border-destructive/50 p-2 text-xs">
          <input
            type="checkbox"
            className="mt-0.5"
            checked={draft.confirmed === replacementKey(change)}
            onChange={(e) => {
              const confirmed = e.target.checked ? replacementKey(change) : null;
              onChange((d) => ({ ...d, confirmed }));
            }}
          />
          <span className="min-w-0 break-words">
            Confermo il cambio di repository
            <br />
            da <span className="font-mono">{change.from}</span>
            <br />a <span className="font-mono">{change.to}</span>
          </span>
        </label>
      )}
    </fieldset>
  );
}
