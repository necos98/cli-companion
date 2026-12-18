// Navigazione della shell: quale vista occupa l'area principale (Home, In attesa di te, Terminali o un
// workspace), quale sezione del workspace è aperta (Sessioni, Task, Codice), quali workspace sono
// aperti (e quali gruppi chiusi) nell'albero della sidebar e il filtro di "In attesa di te". Il workspace mostrato resta
// in `layout.ts` (`viewWorkspaceId`): qui c'è solo ciò che si sceglie dalla sidebar e dalle sezioni.
// Si salva con la sessione (`toSessionNav` / `parseNav`). Ogni transizione ritorna lo stesso stato
// se non cambia nulla.

import { createStore } from "../lib/store.ts";
import type { SessionNav } from "../lib/session.ts";

export type NavView = "home" | "inbox" | "terminals" | "workspace";
export type WorkspaceSection = "sessions" | "tasks" | "code";
/** Vista della sezione Codice. */
export type CodeTab = "git" | "files";

export const NAV_VIEWS: readonly NavView[] = ["home", "inbox", "terminals", "workspace"];
export const WORKSPACE_SECTIONS: readonly WorkspaceSection[] = ["sessions", "tasks", "code"];
export const CODE_TABS: readonly CodeTab[] = ["git", "files"];

export interface NavState {
  view: NavView;
  section: WorkspaceSection;
  codeTab: CodeTab;
  /** Workspace aperti nell'albero della sidebar (anche più d'uno insieme), nell'ordine di apertura. */
  expanded: readonly string[];
  /** Gruppi chiusi nella sidebar (chiavi di `groupKey`): uno nuovo nasce aperto. */
  closedGroups: readonly string[];
  /** Filtro di "In attesa di te": id del workspace, `null` = tutti. */
  inboxFilter: string | null;
}

/** All'avvio si parte sempre dalla Home: da lì si vede cosa lavora e cosa aspetta l'utente. */
export const INITIAL_NAV: NavState = {
  view: "home",
  section: "sessions",
  codeTab: "git",
  expanded: [],
  closedGroups: [],
  inboxFilter: null,
};

/** Applica la modifica; se nessun campo cambia ritorna lo stesso stato. */
function patch(s: NavState, changes: Partial<NavState>): NavState {
  const keys = Object.keys(changes) as (keyof NavState)[];
  return keys.every((k) => Object.is(s[k], changes[k])) ? s : { ...s, ...changes };
}

export function goHome(s: NavState): NavState {
  return patch(s, { view: "home" });
}

/** "In attesa di te", con il filtro di un workspace se dato (senza: resta quello scelto). */
export function goInbox(s: NavState, filter?: string | null): NavState {
  return patch(s, filter === undefined ? { view: "inbox" } : { view: "inbox", inboxFilter: filter });
}

/** La dashboard con i terminali di tutti i workspace. */
export function goTerminals(s: NavState): NavState {
  return patch(s, { view: "terminals" });
}

/** La vista del workspace mostrato, sulla sezione data (senza: quella aperta l'ultima volta). */
export function showWorkspace(s: NavState, section?: WorkspaceSection): NavState {
  return patch(s, section === undefined ? { view: "workspace" } : { view: "workspace", section });
}

export function setCodeTab(s: NavState, codeTab: CodeTab): NavState {
  return patch(s, { codeTab });
}

/** Apre (o lascia aperto) un workspace nell'albero della sidebar. */
export function expand(s: NavState, id: string): NavState {
  return s.expanded.includes(id) ? s : { ...s, expanded: [...s.expanded, id] };
}

/** Apre o chiude un workspace nell'albero della sidebar; gli altri restano come sono. */
export function toggleExpanded(s: NavState, id: string): NavState {
  return s.expanded.includes(id) ? { ...s, expanded: s.expanded.filter((x) => x !== id) } : expand(s, id);
}

/** Apre un gruppo nella sidebar (o lo lascia aperto). */
export function openGroup(s: NavState, key: string): NavState {
  return s.closedGroups.includes(key) ? { ...s, closedGroups: s.closedGroups.filter((k) => k !== key) } : s;
}

/** Rende visibile un workspace nella sidebar: lo apre, con il suo gruppo (`null` = non ne ha). */
export function reveal(s: NavState, id: string, group: string | null): NavState {
  const opened = expand(s, id);
  return group === null ? opened : openGroup(opened, group);
}

/** Apre o chiude un gruppo nella sidebar. */
export function toggleGroup(s: NavState, key: string): NavState {
  return s.closedGroups.includes(key) ? openGroup(s, key) : { ...s, closedGroups: [...s.closedGroups, key] };
}

/** Almeno uno di questi gruppi è chiuso. */
export const hasClosedGroup = (s: NavState, keys: ReadonlySet<string>): boolean =>
  s.closedGroups.some((key) => keys.has(key));

/** Se almeno uno di questi gruppi è chiuso li apre tutti, altrimenti li chiude tutti. Nessun gruppo: stesso stato. */
export function toggleAllGroups(s: NavState, keys: ReadonlySet<string>): NavState {
  if (keys.size === 0) return s;
  const others = s.closedGroups.filter((key) => !keys.has(key));
  return { ...s, closedGroups: hasClosedGroup(s, keys) ? others : [...others, ...keys] };
}

/** Un gruppo rinominato resta aperto o chiuso com'era. */
export function renameGroup(s: NavState, from: string, to: string): NavState {
  if (from === to || !s.closedGroups.includes(from)) return s;
  return { ...s, closedGroups: [...s.closedGroups.filter((k) => k !== from && k !== to), to] };
}

/** Dimentica i gruppi che non ci sono più. Niente da togliere: stesso stato. */
export function retainGroups(s: NavState, keys: ReadonlySet<string>): NavState {
  return s.closedGroups.every((k) => keys.has(k))
    ? s
    : { ...s, closedGroups: s.closedGroups.filter((k) => keys.has(k)) };
}

export function setInboxFilter(s: NavState, inboxFilter: string | null): NavState {
  return patch(s, { inboxFilter });
}

/** Dimentica i workspace che non ci sono più (rimossi o archiviati). Niente da togliere: stesso stato. */
export function retainWorkspaces(s: NavState, ids: ReadonlySet<string>): NavState {
  const expanded = s.expanded.every((id) => ids.has(id)) ? s.expanded : s.expanded.filter((id) => ids.has(id));
  const inboxFilter = s.inboxFilter !== null && !ids.has(s.inboxFilter) ? null : s.inboxFilter;
  return patch(s, { expanded, inboxFilter });
}

/** I terminali del workspace mostrato sono in vista (Sessioni aperta). Altrimenti una pagina li copre. */
export function sessionsInView(s: Pick<NavState, "view" | "section">): boolean {
  return s.view === "workspace" && s.section === "sessions";
}

/** Forma salvata con la sessione: il workspace mostrato è quello del layout. */
export function toSessionNav(s: NavState, workspaceId: string | null): SessionNav {
  return {
    view: s.view,
    section: s.section,
    codeTab: s.codeTab,
    workspaceId,
    expanded: [...s.expanded],
    closedGroups: [...s.closedGroups],
  };
}

const oneOf = <T extends string>(values: readonly T[], v: unknown, fallback: T): T =>
  typeof v === "string" && (values as readonly string[]).includes(v) ? (v as T) : fallback;

const isObj = (v: unknown): v is Record<string, unknown> => typeof v === "object" && v !== null && !Array.isArray(v);

/** Le voci note di un elenco salvato, senza doppioni; tutto il resto si scarta. */
function knownItems(raw: unknown, known: ReadonlySet<string>): string[] {
  const items = Array.isArray(raw) ? raw : [];
  return [...new Set(items.filter((item): item is string => typeof item === "string" && known.has(item)))];
}

export interface RestoredNav {
  nav: NavState;
  /** Workspace da mostrare; `null` = quello del layout ripristinato. */
  workspaceId: string | null;
}

/**
 * Navigazione salvata, validata: valori sconosciuti tornano a quelli iniziali e i workspace e i gruppi
 * che non esistono più si scartano. La vista salvata non conta: l'app si apre sempre sulla Home (sezione,
 * workspace mostrato, workspace aperti e gruppi chiusi nella sidebar si ricordano).
 * Senza `nav` (sessioni fino alla 0.31, anche con la vista Globale) si riparte dall'ultimo workspace attivo.
 */
export function parseNav(
  raw: unknown,
  workspaceIds: Iterable<string>,
  groupKeys: ReadonlySet<string> = new Set(),
): RestoredNav {
  if (!isObj(raw)) return { nav: INITIAL_NAV, workspaceId: null };
  const known = new Set(workspaceIds);
  const workspaceId = typeof raw.workspaceId === "string" && known.has(raw.workspaceId) ? raw.workspaceId : null;
  return {
    nav: {
      view: INITIAL_NAV.view,
      section: oneOf(WORKSPACE_SECTIONS, raw.section, INITIAL_NAV.section),
      codeTab: oneOf(CODE_TABS, raw.codeTab, INITIAL_NAV.codeTab),
      expanded: knownItems(raw.expanded, known),
      closedGroups: knownItems(raw.closedGroups, groupKeys),
      inboxFilter: null,
    },
    workspaceId,
  };
}

export function createNavStore() {
  const store = createStore<NavState>(INITIAL_NAV);
  return {
    ...store,
    goHome: () => store.update(goHome),
    goInbox: (filter?: string | null) => store.update((s) => goInbox(s, filter)),
    goTerminals: () => store.update(goTerminals),
    showWorkspace: (section?: WorkspaceSection) => store.update((s) => showWorkspace(s, section)),
    setCodeTab: (tab: CodeTab) => store.update((s) => setCodeTab(s, tab)),
    expand: (id: string) => store.update((s) => expand(s, id)),
    toggleExpanded: (id: string) => store.update((s) => toggleExpanded(s, id)),
    reveal: (id: string, group: string | null) => store.update((s) => reveal(s, id, group)),
    toggleGroup: (key: string) => store.update((s) => toggleGroup(s, key)),
    toggleAllGroups: (keys: ReadonlySet<string>) => store.update((s) => toggleAllGroups(s, keys)),
    renameGroup: (from: string, to: string) => store.update((s) => renameGroup(s, from, to)),
    retainGroups: (keys: ReadonlySet<string>) => store.update((s) => retainGroups(s, keys)),
    setInboxFilter: (id: string | null) => store.update((s) => setInboxFilter(s, id)),
    retainWorkspaces: (ids: ReadonlySet<string>) => store.update((s) => retainWorkspaces(s, ids)),
  };
}

export const navStore = createNavStore();
