import { useMemo, useState } from "react";
import type { Workspace } from "../../lib/tauri";
import { errorMessage } from "../../lib/errors";
import { folderOf } from "../../lib/gitLink";
import { locationOf } from "../../lib/workspaceLocation";
import FolderLinks from "../git-link/FolderLinks";
import { useConnectRepository } from "../git-link/useConnectRepository";
import { useFolderLinkChoice } from "../git-link/useFolderLinkChoice";
import { Button } from "../ui/button";
import { Section } from "./shared";

interface Props {
  workspace: Workspace;
  /** Un repository è stato collegato: la cartella può averne uno che prima non c'era. */
  onLinked: () => void;
}

/** Workspace › Repository: a che cosa è collegata la cartella, con lo stesso modulo di "Nuovo workspace". */
export default function RepoLinkSection({ workspace, onLinked }: Props) {
  const folder = useMemo(() => folderOf(locationOf(workspace)), [workspace]);
  const choice = useFolderLinkChoice(folder);
  const connection = useConnectRepository();
  const [preparing, setPreparing] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const busy = preparing || connection.running;

  const save = async () => {
    setError(null);
    connection.clear();
    setPreparing(true);
    try {
      const wanted = await choice.prepare();
      if (wanted && (await connection.connect(workspace.id, wanted.repo, wanted.request))) {
        choice.reload();
        onLinked();
      }
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setPreparing(false);
    }
  };

  const shownError = error ?? connection.error;
  return (
    <Section>
      <h3 className="text-[13px] font-medium">Collegamento al repository remoto</h3>
      <FolderLinks choice={choice} disabled={busy} />
      {shownError && (
        <p role="alert" className="text-xs text-destructive">
          Repository non collegato: {shownError}
        </p>
      )}
      {choice.editing && (
        <div className="flex items-center justify-end gap-2">
          {busy && (
            <p role="status" className="flex-1 text-xs text-muted-foreground">
              Collegamento al repository…
            </p>
          )}
          {connection.running && (
            <Button size="sm" variant="outline" onClick={connection.cancel}>
              Annulla
            </Button>
          )}
          <Button size="sm" disabled={busy} onClick={() => void save()}>
            Collega
          </Button>
        </div>
      )}
    </Section>
  );
}
