// Cosa è mostrato nell'area principale: i terminali del workspace mostrato sono in vista solo con la
// sezione Sessioni aperta, quelli di tutti i workspace nella dashboard Terminali; Home, In attesa di te,
// Task e Codice li coprono (restano montati sotto).
// Funzioni pure sullo stato degli archivi, condivise da hook (`hooks/useView.ts`) e azioni.

import { viewWorkspaceId } from "./layout.ts";
import type { LayoutStoreState } from "./layout.ts";
import { sessionsInView } from "./nav.ts";
import type { NavState } from "./nav.ts";

/** Vista effettiva: un workspace senza nessun workspace da mostrare diventa la Home. */
export function shownView(layout: LayoutStoreState, nav: Pick<NavState, "view">): NavState["view"] {
  return nav.view === "workspace" && viewWorkspaceId(layout) === null ? "home" : nav.view;
}

/** La dashboard dei terminali: li dispone lei, non il workspace mostrato. */
export function dashboardShown(nav: Pick<NavState, "view">): boolean {
  return nav.view === "terminals";
}

/** Una pagina copre i terminali: nessuno deve tenere il focus della tastiera né essere raggiungibile con Tab. */
export function overlayShown(layout: LayoutStoreState, nav: Pick<NavState, "view" | "section">): boolean {
  return !dashboardShown(nav) && (viewWorkspaceId(layout) === null || !sessionsInView(nav));
}
