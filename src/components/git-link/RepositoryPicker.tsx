import { useCallback, useId, useMemo, useState } from "react";
import type { GitFolder } from "../../bindings/GitFolder";
import type { GitHubRepository } from "../../bindings/GitHubRepository";
import { filterRepositories } from "../../lib/gitLink";
import { api } from "../../lib/tauri";
import { useLoaded } from "../git/useLoaded";
import { Input } from "../ui/input";

interface Props {
  folder: GitFolder;
  account: string;
  picked: GitHubRepository | null;
  onPick: (repository: GitHubRepository) => void;
}

/** I repository a cui l'account accede, dal più recente, con un filtro. */
export default function RepositoryPicker({ folder, account, picked, onPick }: Props) {
  const group = useId();
  const [query, setQuery] = useState("");
  const loaded = useLoaded(
    "repository di GitHub",
    useCallback(() => api.gitLinkRepositories(folder, account), [folder, account]),
  );
  const all = loaded.status === "ready" ? loaded.data.repositories : null;
  const shown = useMemo(() => filterRepositories(all ?? [], query), [all, query]);

  if (loaded.status === "error") return <p className="text-xs text-destructive">{loaded.message}</p>;
  if (loaded.status === "loading") {
    return (
      <p role="status" className="text-xs text-muted-foreground">
        Lettura dei repository di {account}…
      </p>
    );
  }
  return (
    <div className="flex flex-col gap-2">
      <Input
        type="search"
        aria-label="Filtra i repository"
        placeholder="Filtra i repository"
        value={query}
        onChange={(e) => setQuery(e.target.value)}
        className="h-8 text-[13px]"
      />
      <div
        role="radiogroup"
        aria-label={`Repository di ${account}`}
        className="flex max-h-48 flex-col overflow-y-auto rounded-md border empty:hidden"
      >
        {shown.map((repository) => (
          <label
            key={repository.full_name}
            className="flex cursor-pointer items-center gap-2.5 border-b px-2.5 py-1.5 text-[13px] last:border-b-0 hover:bg-surface-2 has-checked:bg-surface-2 has-focus-visible:ring-1 has-focus-visible:ring-inset has-focus-visible:ring-ring"
          >
            <input
              type="radio"
              name={group}
              checked={picked?.full_name === repository.full_name}
              onChange={() => onPick(repository)}
            />
            <span className="min-w-0 flex-1 truncate">{repository.full_name}</span>
            <span className="flex-none text-[11px] text-muted-foreground">
              {repository.private ? "privato" : "pubblico"}
              {!repository.can_push && ", sola lettura"}
            </span>
          </label>
        ))}
      </div>
      <p role="status" className="text-[11px] text-muted-foreground">
        {shown.length === 0 &&
          (query.trim() === "" ? "Nessun repository." : "Nessun repository corrisponde al filtro.")}
        {loaded.data.truncated && " Sono elencati i più recenti: per gli altri scrivi l'indirizzo."}
      </p>
    </div>
  );
}
