import { useMemo, useState } from "react";
import { applyDefaultsToAllWorkspaces } from "../../app/actions/workspaceDefaults";
import type { WorkspaceDefaults } from "../../bindings/WorkspaceDefaults";
import { useStore } from "../../hooks/useStore";
import { deliveryLabel } from "../../lib/board";
import { normalizeWorkerPermission, workerPermissionLabel } from "../../lib/workerPermission";
import { workspacesToAlign } from "../../lib/workspaceDefaults";
import { workspacesStore } from "../../stores/workspaces";
import { Button } from "../ui/button";
import { SettingRow } from "./shared";

/**
 * Copia i predefiniti nei workspace già presenti, dopo una conferma che dice quanti cambiano e con quali valori
 * (con il bypass anche cosa comporta). Se sono già tutti uguali non c'è nulla da applicare.
 */
export default function ApplyDefaultsRow({ defaults }: { defaults: WorkspaceDefaults }) {
  const list = useStore(workspacesStore, (s) => s.list);
  const [confirming, setConfirming] = useState(false);
  const [applying, setApplying] = useState(false);
  const count = useMemo(() => workspacesToAlign(list, defaults).length, [list, defaults]);

  if (list.length === 0) return null;

  const permission = normalizeWorkerPermission(defaults.worker_permission);
  const asking = confirming && count > 0;

  const apply = async () => {
    setApplying(true);
    await applyDefaultsToAllWorkspaces();
    setApplying(false);
    setConfirming(false);
  };

  const help = asking ? (
    <>
      {count === 1 ? "Cambia 1 workspace" : `Cambiano ${count} workspace`}: permessi “
      {workerPermissionLabel(permission)}”, consegna “{deliveryLabel(defaults.delivery.mode)}”. I valori attuali vanno
      persi.
      {permission === "bypass" && (
        <span className="block text-destructive">
          I worker di tutti i workspace eseguiranno qualsiasi comando senza conferma.
        </span>
      )}
    </>
  ) : count === 0 ? (
    "Tutti i workspace usano già questi valori."
  ) : (
    "Copia permessi e consegna scelti qui sopra in tutti i workspace, anche in quelli archiviati. Vale per i task che partono da ora."
  );

  return (
    <SettingRow title="Workspace già presenti" help={help}>
      {asking ? (
        <>
          {/* Le chiavi evitano che React riusi il pulsante “Applica a tutti”: il focus resterebbe sulla conferma e un
              secondo Invio applicherebbe subito. */}
          <Button key="apply" size="sm" variant="destructive" disabled={applying} onClick={() => void apply()}>
            Sì, applica
          </Button>
          <Button
            key="cancel"
            autoFocus
            size="sm"
            variant="secondary"
            disabled={applying}
            onClick={() => setConfirming(false)}
          >
            Annulla
          </Button>
        </>
      ) : (
        <Button key="ask" size="sm" variant="outline" disabled={count === 0} onClick={() => setConfirming(true)}>
          Applica a tutti i workspace
        </Button>
      )}
    </SettingRow>
  );
}
