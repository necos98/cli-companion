// Azioni proprie della dashboard dei terminali.

import { paneHandles } from "../../lib/terminalScreen";
import { dashboardStore } from "../../stores/dashboard";
import { currentDashboard, currentTerminals } from "../dashboard";

/** Dà la tastiera al terminale dopo (`1`) o prima (`-1`) e lo porta in vista. */
export function stepDashboardPane(delta: 1 | -1): void {
  dashboardStore.step(
    currentTerminals().map((t) => t.key),
    delta,
  );
  const { activeKey } = currentDashboard();
  // Dopo il disegno: passando da un riquadro ingrandito all'altro quello nuovo era nascosto.
  if (activeKey) requestAnimationFrame(() => paneHandles.of(activeKey).reveal?.());
}
