import { useId, useState } from "react";
import { checkAddress } from "../../app/actions/gitLink";
import type { GhAccountList } from "../../bindings/GhAccountList";
import type { GitFolder } from "../../bindings/GitFolder";
import { errorMessage } from "../../lib/errors";
import { accountsProblem, needsAddressCheck, withAddress } from "../../lib/gitLink";
import type { LinkDraft } from "../../lib/gitLink";
import type { Loaded } from "../git/useLoaded";
import { Input } from "../ui/input";
import AccountSelect from "./AccountSelect";

interface Props {
  folder: GitFolder;
  accounts: Loaded<GhAccountList>;
  draft: LinkDraft;
  onChange: (update: (draft: LinkDraft) => LinkDraft) => void;
}

/** Indirizzo scritto o incollato. All'uscita dal campo si controlla e si propone l'account che vi accede. */
export default function AddressFields({ folder, accounts, draft, onChange }: Props) {
  const id = useId();
  const [checking, setChecking] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const check = async () => {
    if (!needsAddressCheck(draft)) return;
    setChecking(true);
    setError(null);
    try {
      const applyTo = await checkAddress(folder, draft);
      onChange(applyTo);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setChecking(false);
    }
  };

  const list = accounts.status === "ready" ? accounts.data : null;
  const problem = accounts.status === "error" ? accounts.message : list && accountsProblem(list);
  return (
    <>
      <div>
        <label htmlFor={id} className="mb-1 block text-xs font-semibold">
          Indirizzo HTTPS o SSH
        </label>
        <Input
          id={id}
          value={draft.address}
          onChange={(e) => {
            const address = e.target.value;
            setError(null);
            onChange((d) => withAddress(d, address));
          }}
          onBlur={() => void check()}
          placeholder="https://github.com/nome/progetto.git"
          spellCheck={false}
          autoComplete="off"
          aria-invalid={error !== null}
        />
        {error && <p className="mt-1 text-xs text-destructive">{error}</p>}
      </div>
      {list?.status === "ok" && (
        <AccountSelect
          accounts={list.accounts}
          value={draft.addressAccount}
          onChange={(addressAccount) => onChange((d) => ({ ...d, addressAccount, accountChosen: true }))}
          emptyLabel="Credenziali di Git"
          help={
            checking
              ? "Ricerca dell'account che può accedere…"
              : (draft.accountProblem ??
                "Vale per i repository di GitHub. Con un indirizzo SSH accede la tua chiave e l'account serve alle pull request.")
          }
        />
      )}
      {problem && <p className="text-xs text-muted-foreground">{problem}</p>}
    </>
  );
}
