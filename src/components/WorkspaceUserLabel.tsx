import { useStore } from "../hooks/useStore";
import { userLabel, usersTooltip } from "../lib/workspaceUsers";
import { cn } from "../lib/utils";
import { gitIdentitiesStore, identitiesOf, usersOf } from "../stores/gitIdentities";

/**
 * Utente git di un workspace, troncato se non ci sta: `@login` o, se non è un login verificato, il nome in
 * corsivo. Con più utenti il primo e quanti altri. Il tooltip dice da dove viene ciascuno. Nessun utente (o non
 * ancora letto): niente.
 */
export default function WorkspaceUserLabel({ workspaceId, className }: { workspaceId: string; className?: string }) {
  const identities = useStore(gitIdentitiesStore, (s) => identitiesOf(s, workspaceId));
  const users = useStore(gitIdentitiesStore, (s) => usersOf(s, workspaceId));
  if (users.length === 0) return null;
  const [first, ...others] = users;
  return (
    <span title={usersTooltip(identities)} className={cn("flex min-w-0 items-center gap-1", className)}>
      <span className="sr-only">Utente git: {users.map(userLabel).join(", ")}</span>
      <span aria-hidden="true" className={cn("truncate", !first.verified && "italic")}>
        {userLabel(first)}
      </span>
      {others.length > 0 && (
        <span aria-hidden="true" className="flex-shrink-0">
          +{others.length}
        </span>
      )}
    </span>
  );
}
