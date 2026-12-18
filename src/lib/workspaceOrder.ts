// Ordinamento dei workspace e dei loro gruppi nella sidebar (trascinamento): logica pura.

import { workspaceBlocks } from "./workspaceGroups.ts";
import type { Groupable, WorkspaceBlock } from "./workspaceGroups.ts";

/** Sposta l'elemento in `from` alla posizione `to` (gli altri scorrono). */
export function moveItem<T>(items: T[], from: number, to: number): T[] {
  if (from === to || from < 0 || to < 0 || from >= items.length || to >= items.length) {
    return items;
  }
  const next = items.slice();
  const [item] = next.splice(from, 1);
  next.splice(to, 0, item);
  return next;
}

/** Dove si rilascia rispetto a una riga; "inside" solo sull'intestazione di un gruppo. */
export type DropPosition = "before" | "after" | "inside";

/** Riga su cui si rilascia: un workspace, un gruppo (`groupRowId`) o la fine dell'elenco. */
export interface DropTarget {
  id: string;
  pos: DropPosition;
}

const GROUP_ROW_PREFIX = "group:";

/** Id di riga di un gruppo nella sidebar (quello di un workspace è il suo id). */
export const groupRowId = (key: string): string => `${GROUP_ROW_PREFIX}${key}`;

export const isGroupRowId = (rowId: string): boolean => rowId.startsWith(GROUP_ROW_PREFIX);

/** Riga vuota in fondo all'elenco: ci si rilascia per uscire da un gruppo che sta per ultimo. */
export const LIST_END_ROW_ID = "list-end";

/** Ciò che cambia con un rilascio: l'ordine di tutti i workspace e, se serve, il gruppo di quello spostato. */
export interface WorkspaceMove {
  ids: string[];
  regroup: { id: string; group: string | null } | null;
}

/** Una voce dell'elenco durante lo spostamento; un workspace senza gruppo è una voce con solo lui. */
interface Slot {
  rowId: string;
  group: string | null;
  ids: string[];
}

function toSlot(block: WorkspaceBlock<Groupable>): Slot {
  return block.kind === "group"
    ? { rowId: groupRowId(block.key), group: block.name, ids: block.members.map((ws) => ws.id) }
    : { rowId: block.ws.id, group: null, ids: [block.ws.id] };
}

const insertAt = <T>(items: readonly T[], at: number, added: readonly T[]): T[] => [
  ...items.slice(0, at),
  ...added,
  ...items.slice(at),
];

/**
 * Cosa cambia rilasciando la riga `dragId` (un workspace o un gruppo intero) su `target`. Accanto a un workspace se ne
 * prende il gruppo (o nessuno); "dentro" un gruppo si va in fondo; accanto a un gruppo, o alla fine dell'elenco, si
 * resta fuori. `workspaces` è l'elenco completo, anche con ricerca e filtri attivi: i nascosti tengono il loro
 * ordine. `null` se non cambia nulla o se una riga non esiste.
 */
export function planMove(workspaces: readonly Groupable[], dragId: string, target: DropTarget): WorkspaceMove | null {
  const slots = workspaceBlocks(workspaces).map(toSlot);
  const source = slots.find((slot) => slot.rowId === dragId || slot.ids.includes(dragId));
  const host = slots.findIndex((slot) => slot.rowId === target.id || slot.ids.includes(target.id));
  if (!source || target.id === dragId || (host < 0 && target.id !== LIST_END_ROW_ID)) return null;

  const wholeGroup = isGroupRowId(dragId);
  const moving = wholeGroup ? source.ids : [dragId];
  // Una voce svuotata resta al suo posto: le posizioni calcolate sull'elenco di partenza valgono ancora.
  const rest = slots.map((slot) => ({ ...slot, ids: slot.ids.filter((id) => !moving.includes(id)) }));

  const onHeader = host >= 0 && slots[host].rowId === target.id;
  const entersGroup = !wholeGroup && host >= 0 && slots[host].group !== null && (!onHeader || target.pos === "inside");
  if (entersGroup && onHeader && slots[host] === source) return null;

  let lists = rest.map((slot) => slot.ids);
  if (entersGroup) {
    const ids = lists[host];
    const at = onHeader ? ids.length : ids.indexOf(target.id) + (target.pos === "before" ? 0 : 1);
    lists[host] = insertAt(ids, at, moving);
  } else {
    const at = host < 0 ? lists.length : host + (target.pos === "before" ? 0 : 1);
    lists = insertAt(lists, at, [moving]);
  }

  const ids = lists.flat();
  const group = entersGroup ? slots[host].group : null;
  const regroup = !wholeGroup && group !== source.group ? { id: dragId, group } : null;
  const unchanged = slots.flatMap((slot) => slot.ids).every((id, i) => id === ids[i]);
  return regroup === null && unchanged ? null : { ids, regroup };
}

/** Posizione del rilascio rispetto alla riga: metà superiore = prima. */
export function dropPositionAt(clientY: number, top: number, height: number): "before" | "after" {
  return clientY < top + height / 2 ? "before" : "after";
}

/** Parte alta dell'intestazione di un gruppo su cui si rilascia prima del gruppo; sul resto si entra. */
const GROUP_HEADER_BEFORE = 1 / 3;

/** Posizione del rilascio di un workspace sull'intestazione di un gruppo: in alto = prima, altrimenti dentro. */
export function headerDropPositionAt(clientY: number, top: number, height: number): "before" | "inside" {
  return clientY < top + height * GROUP_HEADER_BEFORE ? "before" : "inside";
}
