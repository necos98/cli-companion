import { useMemo } from "react";
import type { DragEvent } from "react";
import { applyWorkspaceMove } from "../../app/actions/workspaceGroups";
import {
  dropPositionAt,
  headerDropPositionAt,
  isGroupRowId,
  LIST_END_ROW_ID,
  planMove,
} from "../../lib/workspaceOrder";
import type { DropPosition } from "../../lib/workspaceOrder";
import { visibleWorkspaces, workspacesStore } from "../../stores/workspaces";
import { sidebarStore } from "./sidebarState";

// Trascinamento nella sidebar: un workspace si rilascia accanto a un altro (e ne prende il gruppo), sull'intestazione
// di un gruppo o in fondo all'elenco; un gruppo si trascina dall'intestazione e si rilascia accanto a un altro gruppo
// o a un workspace senza gruppo.

type RowDrag = DragEvent<HTMLElement>;

/** Rilascio: se ordine o gruppo cambiano li salva insieme (un errore compare nella lista, che resta com'era). */
function commitDrop(): void {
  const { dragId, dropTarget } = sidebarStore.getState();
  if (dragId && dropTarget) {
    const move = planMove(visibleWorkspaces(workspacesStore.getState()), dragId, dropTarget);
    if (move) {
      sidebarStore.setError(null);
      applyWorkspaceMove(move).catch((e) => sidebarStore.setError(String(e)));
    }
  }
  sidebarStore.endDrag();
}

/** Gestori per trascinare la riga `rowId`. */
function dragSource(rowId: string) {
  return {
    draggable: true,
    onDragStart: (e: RowDrag) => {
      // Niente trascinamento partendo da campi di testo.
      if ((e.target as HTMLElement).closest("input")) return e.preventDefault();
      e.dataTransfer.effectAllowed = "move";
      e.dataTransfer.setData("text/plain", rowId);
      sidebarStore.startDrag(rowId);
    },
    onDragEnd: () => sidebarStore.endDrag(),
  };
}

/**
 * Gestori per rilasciare sulla riga `rowId` ciò che `accepts` ammette; il resto passa all'elemento che la contiene.
 * `position` dice dove si rilascia, dall'altezza del puntatore nella riga.
 */
function dropZone(
  rowId: string,
  accepts: (dragId: string) => boolean,
  position: (clientY: number, top: number, height: number) => DropPosition,
) {
  const accepted = () => {
    const { dragId } = sidebarStore.getState();
    return dragId !== null && accepts(dragId);
  };
  return {
    onDragOver: (e: RowDrag) => {
      if (!accepted()) return;
      e.preventDefault();
      e.dataTransfer.dropEffect = "move";
      const r = e.currentTarget.getBoundingClientRect();
      sidebarStore.dragOver(rowId, position(e.clientY, r.top, r.height));
    },
    onDrop: (e: RowDrag) => {
      if (!accepted()) return;
      e.preventDefault();
      commitDrop();
    },
  };
}

const isWorkspaceRow = (dragId: string): boolean => !isGroupRowId(dragId);
const isAnyRow = (): boolean => true;

/** Riga del workspace `id`. Dentro un gruppo (`grouped`) un gruppo trascinato riguarda il gruppo che la contiene. */
export function useWorkspaceReorder(id: string, grouped: boolean) {
  return useMemo(
    () => ({ ...dragSource(id), ...dropZone(id, grouped ? isWorkspaceRow : isAnyRow, dropPositionAt) }),
    [id, grouped],
  );
}

/**
 * Gruppo `rowId`: dall'intestazione si trascina tutto il gruppo e ci si rilascia un workspace (in alto = prima del
 * gruppo, altrimenti dentro); sul contenitore si rilascia un altro gruppo, prima o dopo.
 */
export function useGroupReorder(rowId: string) {
  return useMemo(
    () => ({
      header: { ...dragSource(rowId), ...dropZone(rowId, isWorkspaceRow, headerDropPositionAt) },
      container: dropZone(rowId, isGroupRowId, dropPositionAt),
    }),
    [rowId],
  );
}

/** Fondo dell'elenco: ci si rilascia per andare ultimi, fuori dai gruppi. */
export const LIST_END_DROP = dropZone(LIST_END_ROW_ID, isAnyRow, () => "before");
