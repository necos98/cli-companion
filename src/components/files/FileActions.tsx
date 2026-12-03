import { Check, Copy, ExternalLink, FolderSearch } from "lucide-react";
import type { FilesOpenAction } from "../../bindings/FilesOpenAction";
import type { FilesRoot } from "../../bindings/FilesRoot";
import { useCopyToClipboard } from "../../hooks/useCopyToClipboard";
import { report } from "../../lib/errors";
import { api } from "../../lib/tauri";
import PanelHeaderButton from "../tasks/PanelHeaderButton";

interface FileActionsProps {
  workspaceId: string;
  root: FilesRoot;
  /** Percorso relativo dell'elemento. */
  relPath: string;
  /** Il suo percorso assoluto nativo: e' quello che si copia. */
  nativePath: string;
  /** "Apri" ha senso per un file (il backend rifiuta gli eseguibili), non per una cartella. */
  canOpen: boolean;
}

/** Copia percorso, apri con l'app di sistema, mostra nella cartella: azioni su un file o una cartella. */
export default function FileActions({ workspaceId, root, relPath, nativePath, canOpen }: FileActionsProps) {
  const { copied, copy } = useCopyToClipboard("copia del percorso negli appunti");

  const run = (action: FilesOpenAction) => {
    api
      .filesOpen(workspaceId, root, relPath, action)
      .catch((e: unknown) =>
        report(action === "open" ? "apertura del file" : "apertura della cartella", e, { notify: true }),
      );
  };

  return (
    <div role="group" aria-label="Azioni sul percorso" className="flex flex-shrink-0 items-center">
      <PanelHeaderButton
        icon={copied ? Check : Copy}
        iconClassName={copied ? "text-status-finished" : undefined}
        label={copied ? "Percorso copiato" : "Copia percorso"}
        title={`Copia il percorso (${nativePath})`}
        onClick={() => copy(nativePath)}
      />
      {canOpen && (
        <PanelHeaderButton
          icon={ExternalLink}
          label="Apri"
          title="Apri con l'app predefinita del sistema"
          onClick={() => run("open")}
        />
      )}
      <PanelHeaderButton
        icon={FolderSearch}
        label="Mostra nella cartella"
        title="Mostra nella cartella di sistema"
        onClick={() => run("reveal")}
      />
    </div>
  );
}
