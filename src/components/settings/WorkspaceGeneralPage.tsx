import { useState } from "react";
import { Button } from "../ui/button";
import { api } from "../../lib/tauri";
import type { Workspace } from "../../lib/tauri";
import { openWorkspaceLocation } from "../../app/actions/settings";
import { archiveWorkspace, openWorkspaceFolder, removeWorkspace, restoreWorkspace } from "../../app/actions/workspaces";
import { errorMessage } from "../../lib/errors";
import { IS_LINUX } from "../../lib/platform";
import { uiStore } from "../../stores/ui";
import { SaveInput } from "./SaveFields";
import { SettingRow, useWorkspaceOp, workspaceWhere } from "./shared";

interface Props {
  workspace: Workspace;
}

/** Cosa si sta confermando nella zona delle azioni distruttive. */
type Confirming = "archive" | "remove" | null;

/** Segnaposto della shell: quale parte se il campo è vuoto, secondo l'ambiente del workspace. */
function shellPlaceholder(kind: Workspace["kind"]): string {
  if (kind === "wsl") return "default della distro";
  return IS_LINUX ? "default di sistema ($SHELL)" : "powershell.exe";
}

/** Workspace › Generale: nome, cartella, shell; archivia e rimuovi in fondo. */
export default function WorkspaceGeneralPage({ workspace }: Props) {
  const { run } = useWorkspaceOp(workspace.id);
  const [confirming, setConfirming] = useState<Confirming>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  /** Archivia, ripristina o rimuove: azioni con un esito da leggere, l'errore resta qui sotto. */
  const act = async (action: () => Promise<void>, then?: () => void) => {
    setBusy(true);
    setError(null);
    try {
      await action();
      setConfirming(null);
      then?.();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="flex flex-col">
      <SettingRow title="Nome" help="Come compare nella sidebar e nelle impostazioni.">
        <SaveInput
          aria-label="Nome del workspace"
          value={workspace.name}
          validate={(text) => (text.trim() === "" ? "Il nome non può essere vuoto." : null)}
          onCommit={(name) => run(() => api.renameWorkspace(workspace.id, name))}
          className="w-60 max-w-full"
        />
      </SettingRow>

      <SettingRow title="Cartella" help={<span className="font-mono">{workspaceWhere(workspace)}</span>}>
        <Button size="sm" variant="outline" onClick={() => openWorkspaceFolder(workspace.id)}>
          Apri la cartella
        </Button>
        <Button size="sm" variant="outline" onClick={() => openWorkspaceLocation(workspace)}>
          Cambia cartella…
        </Button>
      </SettingRow>

      <SettingRow
        title="Shell"
        help="Per le sessioni di terminale semplice. Vuoto: quella predefinita. Vale per i terminali aperti da ora."
      >
        <SaveInput
          aria-label="Shell del workspace"
          value={workspace.shell ?? ""}
          placeholder={shellPlaceholder(workspace.kind)}
          onCommit={(shell) => run(() => api.setWorkspaceShell(workspace.id, shell === "" ? null : shell))}
          className="w-60 max-w-full font-mono text-[12px]"
        />
      </SettingRow>

      <div className="mt-6 rounded-lg border border-destructive/30 px-3.5">
        {workspace.archived ? (
          <SettingRow title="Ripristina" help="Il workspace torna nella sidebar e la sua coda può ripartire.">
            <Button
              size="sm"
              variant="outline"
              disabled={busy}
              onClick={() => void act(() => restoreWorkspace(workspace.id))}
            >
              Ripristina
            </Button>
          </SettingRow>
        ) : (
          <SettingRow
            title="Archivia"
            help="Chiude le sessioni e ferma la coda. Lo ritrovi in Impostazioni › Workspace."
          >
            {confirming === "archive" ? (
              <>
                <span className="text-xs">Archiviare “{workspace.name}”?</span>
                <Button size="sm" disabled={busy} onClick={() => void act(() => archiveWorkspace(workspace.id))}>
                  Sì, archivia
                </Button>
                <Button size="sm" variant="secondary" onClick={() => setConfirming(null)}>
                  No
                </Button>
              </>
            ) : (
              <Button size="sm" variant="outline" disabled={busy} onClick={() => setConfirming("archive")}>
                Archivia
              </Button>
            )}
          </SettingRow>
        )}

        <SettingRow title="Rimuovi da cli-companion" help="La cartella e i file restano dove sono.">
          {confirming === "remove" ? (
            <>
              <span className="text-xs">Rimuovere “{workspace.name}”?</span>
              <Button
                size="sm"
                variant="destructive"
                disabled={busy}
                onClick={() =>
                  void act(
                    () => removeWorkspace(workspace.id),
                    () => uiStore.openSettings("workspaces"),
                  )
                }
              >
                Sì, rimuovi
              </Button>
              <Button size="sm" variant="secondary" onClick={() => setConfirming(null)}>
                No
              </Button>
            </>
          ) : (
            <Button
              size="sm"
              variant="outline"
              className="text-destructive"
              disabled={busy}
              onClick={() => setConfirming("remove")}
            >
              Rimuovi
            </Button>
          )}
        </SettingRow>
      </div>
      {error && <p className="pt-2 text-xs text-destructive">{error}</p>}
    </div>
  );
}
