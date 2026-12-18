import { Loader2 } from "lucide-react";
import type { GitRepoLink } from "../../bindings/GitRepoLink";
import { linkSummary } from "../../lib/gitLink";
import { ROOT_REPO } from "../../lib/taskForm";
import { userLabel, usersOfIdentities, usersTooltip } from "../../lib/workspaceUsers";
import { Button } from "../ui/button";
import LinkForm from "./LinkForm";
import type { FolderLinkChoice } from "./useFolderLinkChoice";

interface Props {
  choice: FolderLinkChoice;
  /** Collegamento in corso: il modulo resta visibile ma fermo. */
  disabled: boolean;
}

/** I repository di una cartella (o la cartella senza Git), a che cosa sono collegati e il modulo per collegarli. */
export default function FolderLinks({ choice, disabled }: Props) {
  const { links, folder, editing } = choice;
  if (links.status === "loading") {
    return (
      <p role="status" className="flex items-center gap-1.5 text-xs text-muted-foreground">
        <Loader2 className="h-3.5 w-3.5 animate-spin" /> Lettura del repository…
      </p>
    );
  }
  if (links.status === "error") return <p className="text-xs text-muted-foreground">{links.message}</p>;
  if (!folder)
    return <p className="text-xs text-muted-foreground">Scegli una cartella per vedere il suo repository.</p>;

  return (
    <div className="flex flex-col gap-2">
      {links.data.repos.map((link) => {
        const open = editing?.repo === link.repo;
        return (
          <div key={link.repo} className="flex flex-col gap-2 rounded-md border p-2.5">
            <LinkRow
              link={link}
              open={open}
              disabled={disabled}
              onToggle={() => (open ? choice.stop() : choice.start(link.repo))}
            />
            {open && (
              <LinkForm
                folder={folder}
                origin={link.origin}
                draft={editing.draft}
                onChange={choice.change}
                disabled={disabled}
              />
            )}
          </div>
        );
      })}
      {links.data.unread > 0 && (
        <p className="text-xs text-muted-foreground">
          {links.data.unread === 1
            ? "Un altro repository non è mostrato."
            : `Altri ${links.data.unread} repository non sono mostrati.`}
        </p>
      )}
    </div>
  );
}

interface RowProps {
  link: GitRepoLink;
  open: boolean;
  disabled: boolean;
  onToggle: () => void;
}

function LinkRow({ link, open, disabled, onToggle }: RowProps) {
  const identities = link.user ? [link.user] : [];
  const [user] = usersOfIdentities(identities);
  const [openLabel, closeLabel] = link.origin === null ? ["Collega…", "Non collegare"] : ["Cambia…", "Non cambiare"];
  const action = open ? closeLabel : openLabel;
  const name = link.repo === ROOT_REPO ? null : link.repo;
  return (
    <div className="flex items-start gap-2">
      <div className="min-w-0 flex-1 text-xs">
        {name && <p className="truncate font-mono font-semibold">{name}</p>}
        <p className="break-words" title={link.origin ?? undefined}>
          {linkSummary(link)}
        </p>
        {user && (
          <p className="text-muted-foreground" title={usersTooltip(identities)}>
            Utente Git: {userLabel(user)}
          </p>
        )}
        {link.locked !== null && <p className="text-muted-foreground">Non modificabile da qui: {link.locked}.</p>}
      </div>
      {link.locked === null && (
        <Button
          size="sm"
          variant="outline"
          aria-expanded={open}
          aria-label={name ? `${action} ${name}` : undefined}
          disabled={disabled}
          onClick={onToggle}
        >
          {action}
        </Button>
      )}
    </div>
  );
}
