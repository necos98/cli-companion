import type { ReactNode } from "react";
import type { LucideIcon } from "lucide-react";
import type { Workspace } from "../../lib/tauri";
import type { PanelWidthMode } from "../../lib/taskPanelView";

/** Cosa riceve una tab registrata quando e' attiva. */
export interface PanelTabContext {
  workspace: Workspace;
  /** Il pannello e' in modalita' larga. */
  wide: boolean;
}

/** Una tab del pannello del workspace, oltre alla tab Task (che e' sempre la prima). */
export interface PanelTab {
  /** Identificatore stabile: e' quello salvato nelle preferenze. */
  id: string;
  label: string;
  icon: LucideIcon;
  /** Larghezza di partenza finche' l'utente non sceglie (di default stretta). */
  defaultWidth?: PanelWidthMode;
  render: (context: PanelTabContext) => ReactNode;
}

/**
 * Tab registrate dopo la tab Task. Una nuova tab (Git, File) si aggiunge qui: l'header, la
 * tastiera, la larghezza per tab e la persistenza della tab attiva funzionano da sole.
 */
export const EXTRA_PANEL_TABS: readonly PanelTab[] = [];
