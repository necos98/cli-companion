// Stato della chat di un tab: elenco ordinato di voci con id. Logica pura
// (nessun React/Tauri): ogni evento del backend produce un nuovo stato solo se
// qualcosa cambia, e sostituisce solo l'oggetto della voce toccata, cosi' le
// righe memoizzate della vista mantengono la loro identita'.

import type { ChatEvent } from "../bindings/ChatEvent.ts";
import type { ChatItem } from "../bindings/ChatItem.ts";
import type { ChatSessionUsage } from "../bindings/ChatSessionUsage.ts";

export interface ChatViewState {
  usage: ChatSessionUsage | null;
  /** Id delle voci, nell'ordine di arrivo. */
  order: string[];
  byId: Record<string, ChatItem>;
  /** La sorgente e' terminata: l'elenco resta leggibile. */
  closed: boolean;
  closedReason: string | null;
  /** L'agente e' fermo su un dialogo, nel terminale o come scheda: lo dice il backend. */
  dialogOpen: boolean;
}

export const EMPTY_CHAT: ChatViewState = {
  order: [],
  byId: {},
  closed: false,
  closedReason: null,
  usage: null,
  dialogOpen: false,
};

const has = (byId: Record<string, ChatItem>, id: string): boolean => Object.prototype.hasOwnProperty.call(byId, id);

function snapshot(items: readonly ChatItem[], state: ChatViewState): ChatViewState {
  const order: string[] = [];
  const byId: Record<string, ChatItem> = {};
  for (const item of items) {
    // Id ripetuto: l'ultima voce vince, nella posizione della prima.
    if (!has(byId, item.id)) order.push(item.id);
    byId[item.id] = item;
  }
  return { ...state, order, byId };
}

function upsert(state: ChatViewState, item: ChatItem): ChatViewState {
  const byId = { ...state.byId, [item.id]: item };
  const order = has(state.byId, item.id) ? state.order : [...state.order, item.id];
  return { ...state, order, byId };
}

function appendText(state: ChatViewState, id: string, delta: string): ChatViewState {
  const item = has(state.byId, id) ? state.byId[id] : undefined;
  if (delta === "" || (item?.kind !== "assistant" && item?.kind !== "reasoning")) return state;
  return { ...state, byId: { ...state.byId, [id]: { ...item, text: item.text + delta } } };
}

function remove(state: ChatViewState, id: string): ChatViewState {
  if (!has(state.byId, id)) return state;
  const { [id]: _removed, ...byId } = state.byId;
  return { ...state, order: state.order.filter((o) => o !== id), byId };
}

function close(state: ChatViewState, reason: string | null): ChatViewState {
  return state.closed && state.closedReason === reason ? state : { ...state, closed: true, closedReason: reason };
}

/** Applica un evento; evento senza effetto = stesso stato. */
export function applyChatEvent(state: ChatViewState, event: ChatEvent): ChatViewState {
  switch (event.kind) {
    case "usage-updated":
      return { ...state, usage: event.usage };
    case "snapshot":
      return snapshot(event.items, state);
    case "upsert":
      return upsert(state, event.item);
    case "append-text":
      return appendText(state, event.id, event.delta);
    case "remove":
      return remove(state, event.id);
    case "dialog-changed":
      return state.dialogOpen === event.open ? state : { ...state, dialogOpen: event.open };
    case "closed":
      return close(state, event.reason);
  }
}
