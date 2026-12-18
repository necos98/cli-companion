import { useId } from "react";
import type { GhAccount } from "../../bindings/GhAccount";
import { selectClass } from "../settings/shared";

interface Props {
  accounts: readonly GhAccount[];
  value: string | null;
  onChange: (login: string | null) => void;
  /** Voce per "nessun account"; assente = un account serve. */
  emptyLabel?: string;
  help?: string;
}

/** Scelta di un account di GitHub CLI. Vale per il solo repository: quello attivo di `gh` non cambia. */
export default function AccountSelect({ accounts, value, onChange, emptyLabel, help }: Props) {
  const id = useId();
  const helpId = useId();
  return (
    <div>
      <label htmlFor={id} className="mb-1 block text-xs font-semibold">
        Account GitHub
      </label>
      <select
        id={id}
        aria-describedby={help ? helpId : undefined}
        className={selectClass}
        value={value ?? ""}
        onChange={(e) => onChange(e.target.value || null)}
      >
        {emptyLabel !== undefined && <option value="">{emptyLabel}</option>}
        {accounts.map(({ login, active }) => (
          <option key={login} value={login}>
            {active ? `${login} (attivo in gh)` : login}
          </option>
        ))}
      </select>
      {help && (
        <p id={helpId} className="mt-1 text-[11px] text-muted-foreground">
          {help}
        </p>
      )}
    </div>
  );
}
