import type { ReactNode } from "react";
import { FolderTree, GitBranch } from "lucide-react";
import type { LucideIcon } from "lucide-react";
import type { Workspace } from "../../lib/tauri";
import type { PanelWidthMode } from "../../lib/taskPanelView";
import FileTab from "../files/FileTab";
import GitTab from "../git/GitTab";

/** Cosa riceve una tab registrata quando e' attiva. */
export interface PanelTabContext {
  workspace: Workspace;
  /** Il pannello e' in modalita' larga. */
  wide: boolean;
  /** Cambia la larghezza del pannello (la tab Git si allarga quando si apre un commit). */
  setWidth: (mode: PanelWidthMode) => void;
  /** Apre il Tasks Manager del workspace, col dettaglio di `taskId` se dato. */
  onOpenManager: (taskId?: string) => void;
  /** Mette a fuoco un tab nella griglia dei terminali (es. il worker di un task in corso). */
  onFocusTab: (tabId: string) => void;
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
export const EXTRA_PANEL_TABS: readonly PanelTab[] = [
  {
    id: "git",
    label: "Git",
    icon: GitBranch,
    render: (context) => <GitTab {...context} />,
  },
  {
    id: "file",
    label: "File",
    icon: FolderTree,
    render: (context) => <FileTab {...context} />,
  },
];
