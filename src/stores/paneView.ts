// Vista scelta per ogni tab (Terminale o Chat), per chiave. Un tab senza voce
// mostra il terminale. Ogni transizione ritorna lo stesso stato se non cambia
// nulla, cosi' l'archivio non notifica.

import { createStore } from "../lib/store.ts";

export type PaneView = "terminal" | "chat";

export const DEFAULT_PANE_VIEW: PaneView = "terminal";

export type PaneViewState = Readonly<Record<string, PaneView>>;

export const INITIAL_PANE_VIEWS: PaneViewState = {};

const has = (s: PaneViewState, tabId: string): boolean => Object.prototype.hasOwnProperty.call(s, tabId);

export function paneViewOf(s: PaneViewState, tabId: string): PaneView {
  return has(s, tabId) ? s[tabId] : DEFAULT_PANE_VIEW;
}

/** Scelta la vista di un tab; la vista predefinita non lascia voci. */
export function setPaneView(s: PaneViewState, tabId: string, view: PaneView): PaneViewState {
  if (paneViewOf(s, tabId) === view) return s;
  if (view === DEFAULT_PANE_VIEW) return forgetTab(s, tabId);
  return { ...s, [tabId]: view };
}

/** Tab chiuso: se ne dimentica la vista. */
export function forgetTab(s: PaneViewState, tabId: string): PaneViewState {
  if (!has(s, tabId)) return s;
  const { [tabId]: _removed, ...rest } = s;
  return rest;
}

export function createPaneViewStore() {
  const store = createStore<PaneViewState>(INITIAL_PANE_VIEWS);
  return {
    ...store,
    choose: (tabId: string, view: PaneView) => store.update((s) => setPaneView(s, tabId, view)),
    forget: (tabId: string) => store.update((s) => forgetTab(s, tabId)),
  };
}

export const paneViewStore = createPaneViewStore();
