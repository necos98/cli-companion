import { useEffect } from "react";
import {
  loadWorkspaceDefaults,
  saveDefaultDelivery,
  saveDefaultWorkerPermission,
} from "../../app/actions/workspaceDefaults";
import { useStore } from "../../hooks/useStore";
import { DELIVERY_MODES, deliveryHelp, deliveryLabel } from "../../lib/board";
import type { DeliveryMode } from "../../lib/board";
import { effectiveWorkerAgentId } from "../../lib/workerAgent";
import { normalizeWorkerPermission } from "../../lib/workerPermission";
import { configStore } from "../../stores/config";
import { workspaceDefaultsStore } from "../../stores/workspaceDefaults";
import ApplyDefaultsRow from "./ApplyDefaultsRow";
import DeliveryOptionRows from "./DeliveryOptionRows";
import WorkerPermissionRow from "./WorkerPermissionRow";
import { SettingRow, SettingsGroup, rowSelectClass } from "./shared";

/**
 * App › Workspace, gruppo “Nuovi workspace”: permessi dei worker e consegna copiati in ogni workspace quando lo si
 * aggiunge. Poi si cambiano nelle sue pagine Automazione e Consegna; quelli già presenti cambiano solo con
 * “Applica a tutti i workspace” (`ApplyDefaultsRow`).
 */
export default function NewWorkspaceDefaults() {
  const defaults = useStore(workspaceDefaultsStore, (s) => s.defaults);
  const loadError = useStore(workspaceDefaultsStore, (s) => s.loadError);
  const profiles = useStore(configStore, (s) => s.agentProfiles);
  // Un workspace appena aggiunto esegue i worker con l'agente predefinito.
  const agentId = effectiveWorkerAgentId({}, profiles);
  const bypassNote = profiles.find((p) => p.agent_id === agentId)?.worker_permissions?.bypass_note;

  useEffect(() => {
    void loadWorkspaceDefaults();
  }, []);

  return (
    <>
      <SettingsGroup>Nuovi workspace</SettingsGroup>
      <p className="pb-1 text-[12px] text-muted-foreground">
        Ogni workspace aggiunto da ora ne riceve una copia, che poi si cambia nelle sue pagine Automazione e Consegna.
        Quelli già presenti cambiano solo con “Applica a tutti i workspace”.
      </p>
      {!defaults && !loadError && <p className="py-3 text-[12px] text-muted-foreground">Caricamento…</p>}
      {loadError && <p className="py-3 text-xs text-destructive">{loadError}</p>}
      {defaults && (
        <>
          <WorkerPermissionRow
            title="Permessi dei worker"
            value={normalizeWorkerPermission(defaults.worker_permission)}
            help="Cosa possono fare da soli i worker di un nuovo workspace: il livello massimo."
            bypassNote={bypassNote}
            onChange={(mode) => void saveDefaultWorkerPermission(mode)}
          />
          <SettingRow title="Consegna" help={deliveryHelp(defaults.delivery.mode)}>
            <select
              aria-label="Modalità di consegna"
              value={defaults.delivery.mode}
              onChange={(e) => void saveDefaultDelivery({ mode: e.target.value as DeliveryMode })}
              className={rowSelectClass}
            >
              {DELIVERY_MODES.map((mode) => (
                <option key={mode} value={mode}>
                  {deliveryLabel(mode)}
                </option>
              ))}
            </select>
          </SettingRow>
          <DeliveryOptionRows delivery={defaults.delivery} onChange={(patch) => void saveDefaultDelivery(patch)} />
          <ApplyDefaultsRow defaults={defaults} />
        </>
      )}
    </>
  );
}
