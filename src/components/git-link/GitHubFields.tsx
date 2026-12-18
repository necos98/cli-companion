import { useEffect } from "react";
import type { GhAccountList } from "../../bindings/GhAccountList";
import type { GitFolder } from "../../bindings/GitFolder";
import { accountsProblem, withAccount } from "../../lib/gitLink";
import type { LinkDraft } from "../../lib/gitLink";
import type { Loaded } from "../git/useLoaded";
import AccountSelect from "./AccountSelect";
import NewRepositoryFields from "./NewRepositoryFields";
import RepositoryPicker from "./RepositoryPicker";

interface Props {
  folder: GitFolder;
  accounts: Loaded<GhAccountList>;
  draft: LinkDraft;
  onChange: (update: (draft: LinkDraft) => LinkDraft) => void;
}

/** Ciò che richiede GitHub CLI: l'account, poi uno dei suoi repository o uno nuovo. */
export default function GitHubFields({ folder, accounts, draft, onChange }: Props) {
  const list = accounts.status === "ready" && accounts.data.status === "ok" ? accounts.data.accounts : null;
  const first = list?.[0]?.login;

  // Il primo è quello attivo in `gh`.
  useEffect(() => {
    if (first !== undefined) onChange((d) => (d.account === null ? withAccount(d, first) : d));
  }, [first, onChange]);

  if (accounts.status === "loading") {
    return (
      <p role="status" className="text-xs text-muted-foreground">
        Lettura degli account di GitHub CLI…
      </p>
    );
  }
  if (accounts.status === "error") return <p className="text-xs text-destructive">{accounts.message}</p>;
  if (!list) return <p className="text-xs text-muted-foreground">{accountsProblem(accounts.data)}</p>;

  const { account } = draft;
  return (
    <>
      <AccountSelect
        accounts={list}
        value={account}
        onChange={(login) => login !== null && onChange((d) => withAccount(d, login))}
      />
      {account !== null && draft.mode === "pick" && (
        <RepositoryPicker
          folder={folder}
          account={account}
          picked={draft.picked}
          onPick={(picked) => onChange((d) => ({ ...d, picked }))}
        />
      )}
      {account !== null && draft.mode === "create" && (
        <NewRepositoryFields folder={folder} account={account} draft={draft} onChange={onChange} />
      )}
    </>
  );
}
