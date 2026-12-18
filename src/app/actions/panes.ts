// Azioni sui pannelli della griglia: attivazione, massimizza, vista e
// trascinamento delle intestazioni (riordino nel gruppo). Nella dashboard dei
// terminali valgono per lei e non toccano la disposizione dei workspace.

import { reorderTabs, setActivePane, toggleMaximize } from "../../lib/layout";
import { dashboardStore } from "../../stores/dashboard";
import { layoutStore, shownPaneLayouts } from "../../stores/layout";
import { navStore } from "../../stores/nav";
import { paneDragStore } from "../../stores/paneDrag";
import type { PaneView } from "../../stores/paneView";
import { dashboardShown } from "../../stores/view";
import { choosePaneView } from "./chat";

const inDashboard = (): boolean => dashboardShown(navStore.getState());

export function activatePane(key: string): void {
  if (inDashboard()) dashboardStore.activate(key);
  else layoutStore.apply((l) => setActivePane(l, key));
}

export function toggleMaximizePane(key: string): void {
  if (inDashboard()) dashboardStore.toggleMaximized(key);
  else layoutStore.apply((l) => toggleMaximize(l, key));
}

/** Chat o terminale nel pannello: dalla dashboard vale solo lì, la scelta per il workspace non cambia. */
export function switchPaneView(key: string, view: PaneView): void {
  if (inDashboard()) dashboardStore.chooseView(key, view);
  else choosePaneView(key, view);
}

export function paneDragStart(id: string): void {
  paneDragStore.start(id);
}

/** Il puntatore è sopra `id`: bersaglio solo se è un altro pannello dello stesso gruppo. */
export function paneDragOver(id: string): void {
  paneDragStore.dragOver(id, shownPaneLayouts(layoutStore.getState()));
}

export function paneDragLeave(id: string): void {
  paneDragStore.leave(id);
}

export function paneDragEnd(): void {
  paneDragStore.end();
}

export function paneDrop(id: string): void {
  const { from } = paneDragStore.getState();
  if (from && from !== id) layoutStore.apply((l) => reorderTabs(l, from, id));
  paneDragStore.end();
}
