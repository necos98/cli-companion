// Favicon dei progetti visibili, pronte per un `<img>`: lette dalla riga del workspace
// nella sidebar, dalla sua intestazione, dalla sua scheda nella Home e dal suo gruppo. Le aggiorna `app/favicons.ts`.

import { createStore } from "../lib/store.ts";
import { faviconSrc } from "../lib/favicons.ts";
import type { WorkspaceFavicon } from "../bindings/WorkspaceFavicon.ts";

export interface ProjectFavicon {
  /** Impronta dell'immagine: una favicon con la stessa impronta non cambia lo stato. */
  revision: string;
  /** URL `data:` dell'immagine. */
  src: string;
}

export interface FaviconsState {
  /** Favicon per id di workspace; assente = nessuna (o non ancora letta). */
  icons: Readonly<Record<string, ProjectFavicon>>;
}

export const INITIAL_FAVICONS: FaviconsState = { icons: {} };

function without(s: FaviconsState, id: string): FaviconsState {
  if (!Object.prototype.hasOwnProperty.call(s.icons, id)) return s;
  const icons = { ...s.icons };
  delete icons[id];
  return { icons };
}

/** Memorizza la favicon del workspace; `null` (o un contenuto non mostrabile) la toglie. Uguale: stesso stato. */
export function setFavicon(s: FaviconsState, id: string, favicon: WorkspaceFavicon | null): FaviconsState {
  const src = favicon ? faviconSrc(favicon) : null;
  if (!favicon || src === null) return without(s, id);
  const current = s.icons[id];
  if (current?.revision === favicon.revision && current.src === src) return s;
  return { icons: { ...s.icons, [id]: { revision: favicon.revision, src } } };
}

/** Toglie i workspace che non sono tra `keep` (rimossi o archiviati). Niente da togliere: stesso stato. */
export function retain(s: FaviconsState, keep: ReadonlySet<string>): FaviconsState {
  const ids = Object.keys(s.icons);
  if (ids.every((id) => keep.has(id))) return s;
  return { icons: Object.fromEntries(Object.entries(s.icons).filter(([id]) => keep.has(id))) };
}

// Selettori: il valore restituito è stabile finché il dato non cambia.

export const faviconSrcOf = (s: FaviconsState, id: string): string | undefined => s.icons[id]?.src;

/** Favicon del primo di questi workspace che ne ha una, nell'ordine dato (icona di un gruppo). */
export function firstFaviconSrcOf(s: FaviconsState, workspaces: readonly { id: string }[]): string | undefined {
  const owner = workspaces.find((ws) => hasFavicon(s, ws.id));
  return owner && faviconSrcOf(s, owner.id);
}

export const hasFavicon = (s: FaviconsState, id: string): boolean => s.icons[id] !== undefined;

export function createFaviconsStore() {
  const store = createStore<FaviconsState>(INITIAL_FAVICONS);
  return {
    ...store,
    setFavicon: (id: string, favicon: WorkspaceFavicon | null) => store.update((s) => setFavicon(s, id, favicon)),
    retain: (keep: ReadonlySet<string>) => store.update((s) => retain(s, keep)),
  };
}

export const faviconsStore = createFaviconsStore();
