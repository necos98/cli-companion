// Confronto tra i predefiniti dei nuovi workspace e i workspace già presenti.
// File a zero dipendenze: importabile sia dall'app sia dai test `node --test`.

import type { Workspace } from "../bindings/Workspace.ts";
import type { WorkspaceDefaults } from "../bindings/WorkspaceDefaults.ts";
import { normalizeDelivery } from "./board.ts";
import { normalizeWorkerPermission } from "./workerPermission.ts";

type Compared = Pick<Workspace, "worker_permission" | "delivery">;

/**
 * I workspace che cambierebbero applicando i predefiniti a tutti (archiviati compresi). Il metodo di merge conta
 * solo con la PR: nelle altre modalità non ha effetto e le impostazioni non lo mostrano.
 */
export function workspacesToAlign<T extends Compared>(list: readonly T[], defaults: WorkspaceDefaults): T[] {
  const permission = normalizeWorkerPermission(defaults.worker_permission);
  const delivery = normalizeDelivery(defaults.delivery);
  return list.filter(
    (ws) =>
      normalizeWorkerPermission(ws.worker_permission) !== permission ||
      ws.delivery.mode !== delivery.mode ||
      ws.delivery.parallel !== delivery.parallel ||
      (delivery.mode === "pr" && ws.delivery.merge_method !== delivery.merge_method),
  );
}
