import { IS_LINUX } from "../lib/platform";
import { useEffect, useRef, useState } from "react";
import { Button } from "./ui/button";
import {
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  DIALOG_COMPACT,
} from "./ui/dialog";
import { Input } from "./ui/input";
import { errorMessage } from "../lib/errors";
import { folderOf } from "../lib/gitLink";
import { api } from "../lib/tauri";
import type { Workspace } from "../lib/tauri";
import type { NewProject } from "../bindings/NewProject";
import { EMPTY_LOCATION } from "../lib/workspaceLocation";
import FolderLinks from "./git-link/FolderLinks";
import { useConnectRepository } from "./git-link/useConnectRepository";
import { useFolderLinkChoice } from "./git-link/useFolderLinkChoice";
import NewProjectPicker from "./new-projects/NewProjectPicker";
import { LocationKindToggle, LocationPathFields } from "./workspace-location/LocationFields";
import { useWorkspaceLocation } from "./workspace-location/useWorkspaceLocation";

interface Props {
  isOpen: boolean;
  onClose: () => void;
  onAdded: (ws: Workspace) => void;
}

export default function AddWorkspaceDialog({ isOpen, onClose, onAdded }: Props) {
  const [name, setName] = useState("");
  const [shell, setShell] = useState("");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  // Aggiunta e collegamento sono due passi: se il secondo fallisce il workspace c'è già e si riprova solo quello.
  const [added, setAdded] = useState<Workspace | null>(null);
  const loc = useWorkspaceLocation(isOpen, setError);
  const { reset } = loc;
  const link = useFolderLinkChoice(isOpen ? folderOf(loc.fields) : null);
  const { stop: stopLink } = link;
  const connection = useConnectRepository();
  const { clear: clearConnection } = connection;
  // Il dialogo è stato chiuso mentre salvava: ciò che arriva dopo non riguarda la prossima apertura.
  const opening = useRef(0);

  // Ogni apertura riparte da un modulo vuoto: il progetto appena aggiunto non si ripropone.
  useEffect(() => {
    opening.current += 1;
    if (!isOpen) return;
    setName("");
    setShell("");
    setError(null);
    setSaving(false);
    setAdded(null);
    stopLink();
    clearConnection();
    reset(EMPTY_LOCATION);
  }, [isOpen, reset, stopLink, clearConnection]);

  const pickProject = (project: NewProject) => {
    setError(null);
    setName(project.name);
    loc.setWinPath(project.path);
  };

  const close = () => {
    connection.cancel();
    onClose();
  };

  const save = async () => {
    const current = opening.current;
    const stillOpen = () => opening.current === current;
    setError(null);
    const choice = loc.choose();
    if (!choice.ok) {
      setError(choice.error);
      return;
    }
    setSaving(true);
    try {
      const wanted = await link.prepare();
      if (!stillOpen()) return;
      let ws = added;
      if (ws === null) {
        ws = await api.addWorkspace({ name: name.trim(), ...choice.location, shell: shell.trim() || undefined });
        onAdded(ws);
        if (!stillOpen()) return;
        setAdded(ws);
      }
      const done = wanted === null || (await connection.connect(ws.id, wanted.repo, wanted.request));
      if (done && stillOpen()) onClose();
    } catch (e) {
      if (stillOpen()) setError(errorMessage(e));
    } finally {
      if (stillOpen()) setSaving(false);
    }
  };

  const status = connection.running ? "Collegamento al repository…" : saving ? "Salvataggio…" : null;

  return (
    <Dialog
      open={isOpen}
      onOpenChange={(o) => {
        if (!o) close();
      }}
    >
      <DialogContent className={DIALOG_COMPACT}>
        <DialogHeader>
          <DialogTitle>Nuovo workspace</DialogTitle>
        </DialogHeader>

        <DialogBody className="gap-3">
          {added ? (
            <p className="text-sm">
              Il workspace <b>{added.name}</b> è stato aggiunto. Puoi collegarlo ora, o più tardi da Impostazioni ›
              Repository.
            </p>
          ) : (
            <>
              <LocationKindToggle loc={loc} />

              {loc.fields.kind === "windows" && (
                <NewProjectPicker selectedPath={loc.fields.winPath} onPick={pickProject} onError={setError} />
              )}

              <div>
                <p className="mb-1 text-xs font-semibold">Nome (opzionale)</p>
                <Input value={name} onChange={(e) => setName(e.target.value)} placeholder="Default: nome cartella" />
              </div>

              <LocationPathFields loc={loc} />
            </>
          )}

          <section aria-labelledby="add-workspace-git">
            <h3 id="add-workspace-git" className="mb-1 text-xs font-semibold">
              Repository Git (opzionale)
            </h3>
            <FolderLinks choice={link} disabled={saving} />
          </section>

          {!added && (
            <div>
              <p className="mb-1 text-xs font-semibold">Shell (opzionale)</p>
              <Input
                value={shell}
                onChange={(e) => setShell(e.target.value)}
                placeholder={
                  loc.fields.kind === "windows"
                    ? IS_LINUX
                      ? "default di sistema ($SHELL)"
                      : "powershell.exe"
                    : "default della distro"
                }
              />
            </div>
          )}

          {error && (
            <p role="alert" className="text-xs text-destructive">
              {error}
            </p>
          )}
          {connection.error && (
            <p role="alert" className="text-xs text-destructive">
              Repository non collegato: {connection.error}
            </p>
          )}
          {status && (
            <p role="status" className="text-xs text-muted-foreground">
              {status}
            </p>
          )}
        </DialogBody>

        <DialogFooter>
          {connection.running ? (
            <Button variant="outline" onClick={connection.cancel}>
              Annulla il collegamento
            </Button>
          ) : (
            <Button variant="outline" onClick={close}>
              {added ? "Chiudi" : "Annulla"}
            </Button>
          )}
          <Button disabled={saving || (added !== null && link.editing === null)} onClick={() => void save()}>
            {saving ? "Attendi…" : added ? "Collega" : "Salva"}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
