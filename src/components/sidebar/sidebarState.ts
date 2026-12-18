// Stato dell'interfaccia della sidebar condiviso tra le righe: rinomina,
// conferme, operazione in corso, errore e trascinamento (i workspace aperti
// nell'albero stanno in `stores/nav.ts`, salvati con la sessione). Ogni
// transizione ritorna lo stesso stato se non cambia nulla; le righe leggono
// solo la propria fetta (`rowView`). Una riga è un workspace (il suo id) o un
// gruppo (`groupRowId`).

import { createStore } from "../../lib/store.ts";
import type { DropPosition, DropTarget } from "../../lib/workspaceOrder.ts";

export interface SidebarState {
  editingId: string | null;
  editingName: string;
  /** Gruppo esistente che ha già il nome scritto: si chiede se unirli. */
  mergeName: string | null;
  confirmingId: string | null;
  archivingId: string | null;
  /** Riga con un'operazione di rinomina/rimozione/archiviazione/scioglimento in corso. */
  busyId: string | null;
  /** Errore dell'ultima operazione, mostrato nell'intestazione della lista. */
  error: string | null;
  /** Trascinamento per l'ordine: riga trascinata e posizione di rilascio. */
  dragId: string | null;
  dropTarget: DropTarget | null;
}

export const INITIAL_SIDEBAR: SidebarState = {
  editingId: null,
  editingName: "",
  mergeName: null,
  confirmingId: null,
  archivingId: null,
  busyId: null,
  error: null,
  dragId: null,
  dropTarget: null,
};

/** Applica la modifica; se nessun campo cambia ritorna lo stesso stato. */
function patch(s: SidebarState, changes: Partial<SidebarState>): SidebarState {
  const keys = Object.keys(changes) as (keyof SidebarState)[];
  return keys.every((k) => Object.is(s[k], changes[k])) ? s : { ...s, ...changes };
}

/** Avvia la rinomina: azzera errore e conferme di qualsiasi riga. */
export function startEdit(s: SidebarState, id: string, name: string): SidebarState {
  return patch(s, {
    error: null,
    confirmingId: null,
    archivingId: null,
    editingId: id,
    editingName: name,
    mergeName: null,
  });
}

export function setEditingName(s: SidebarState, name: string): SidebarState {
  return patch(s, { editingName: name, mergeName: null });
}

/** Il nome scritto è di un altro gruppo (`name`): serve una conferma per unirli. Cambiare il nome la annulla. */
export function askMerge(s: SidebarState, name: string): SidebarState {
  return patch(s, { mergeName: name });
}

export function stopEdit(s: SidebarState): SidebarState {
  return patch(s, { editingId: null, mergeName: null });
}

/** Chiede conferma della rimozione, o dello scioglimento di un gruppo (esclude quella dell'archiviazione). */
export function askRemove(s: SidebarState, id: string): SidebarState {
  return patch(s, { error: null, archivingId: null, confirmingId: id });
}

/** Chiede conferma dell'archiviazione (esclude quella della rimozione). */
export function askArchive(s: SidebarState, id: string): SidebarState {
  return patch(s, { error: null, confirmingId: null, archivingId: id });
}

export function cancelRemove(s: SidebarState): SidebarState {
  return patch(s, { confirmingId: null });
}

export function cancelArchive(s: SidebarState): SidebarState {
  return patch(s, { archivingId: null });
}

/** Inizia un'operazione sulla riga: errore azzerato, pulsanti disabilitati. */
export function beginBusy(s: SidebarState, id: string): SidebarState {
  return patch(s, { busyId: id, error: null });
}

export function endBusy(s: SidebarState): SidebarState {
  return patch(s, { busyId: null });
}

export function setError(s: SidebarState, error: string | null): SidebarState {
  return patch(s, { error });
}

export function startDrag(s: SidebarState, id: string): SidebarState {
  return patch(s, { dragId: id });
}

/** Posizione di rilascio sopra la riga `id`; stesso stato se è già quella. */
export function dragOver(s: SidebarState, id: string, pos: DropPosition): SidebarState {
  const d = s.dropTarget;
  return d && d.id === id && d.pos === pos ? s : patch(s, { dropTarget: { id, pos } });
}

export function endDrag(s: SidebarState): SidebarState {
  return patch(s, { dragId: null, dropTarget: null });
}

/** Ciò che una riga disegna: le altre righe non lo vedono cambiare. */
export interface RowView {
  editing: boolean;
  confirming: boolean;
  archiving: boolean;
  busy: boolean;
  dragging: boolean;
  /** Dove disegnare la barra di rilascio sulla riga (mai sulla riga trascinata). */
  drop: DropPosition | null;
}

export function rowView(s: SidebarState, id: string): RowView {
  return {
    editing: s.editingId === id,
    confirming: s.confirmingId === id,
    archiving: s.archivingId === id,
    busy: s.busyId === id,
    dragging: s.dragId === id,
    drop: s.dragId !== null && s.dragId !== id && s.dropTarget?.id === id ? s.dropTarget.pos : null,
  };
}

export function createSidebarStore() {
  const store = createStore<SidebarState>(INITIAL_SIDEBAR);
  return {
    ...store,
    startEdit: (id: string, name: string) => store.update((s) => startEdit(s, id, name)),
    setEditingName: (name: string) => store.update((s) => setEditingName(s, name)),
    askMerge: (name: string) => store.update((s) => askMerge(s, name)),
    stopEdit: () => store.update(stopEdit),
    askRemove: (id: string) => store.update((s) => askRemove(s, id)),
    askArchive: (id: string) => store.update((s) => askArchive(s, id)),
    cancelRemove: () => store.update(cancelRemove),
    cancelArchive: () => store.update(cancelArchive),
    beginBusy: (id: string) => store.update((s) => beginBusy(s, id)),
    endBusy: () => store.update(endBusy),
    setError: (error: string | null) => store.update((s) => setError(s, error)),

    startDrag: (id: string) => store.update((s) => startDrag(s, id)),
    dragOver: (id: string, pos: DropPosition) => store.update((s) => dragOver(s, id, pos)),
    endDrag: () => store.update(endDrag),
  };
}

export const sidebarStore = createSidebarStore();
