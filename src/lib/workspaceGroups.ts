// Gruppi di workspace (sidebar e Home). Un gruppo è solo un nome scritto nei suoi workspace: esiste finché ne ha e
// sta dove sta il primo. Le regole sul nome sono quelle del backend (`workspaces/groups.rs`). Pura.

import { normalizeSearch } from "./textSearch.ts";

/** Lunghezza massima del nome di un gruppo (`MAX_GROUP_NAME_LEN` nel backend). */
export const MAX_GROUP_NAME_LENGTH = 40;

/** Ciò che serve di un workspace per raggrupparlo. */
export interface Groupable {
  id: string;
  group?: string;
}

/** Nome senza spazi ai bordi né ripetuti all'interno. */
export const cleanGroupName = (name: string): string => name.trim().replace(/\s+/g, " ");

/** Ciò che identifica un gruppo, comunque ne sia scritto il nome. */
export const groupKey = (name: string): string => cleanGroupName(name).toLowerCase();

/** Chiave del gruppo di un workspace, `null` se non ne ha uno. */
export const groupKeyOf = (ws: Pick<Groupable, "group">): string | null => groupKey(ws.group ?? "") || null;

export interface WorkspaceGroup<T> {
  kind: "group";
  key: string;
  name: string;
  /** Tutti i suoi workspace: pallino e contatori valgono anche per quelli nascosti da ricerca e filtri. */
  members: readonly T[];
  /** Quelli da elencare. */
  shown: readonly T[];
}

export interface SingleWorkspace<T> {
  kind: "workspace";
  ws: T;
}

/** Una voce dell'elenco: un gruppo con i suoi workspace o un workspace senza gruppo. */
export type WorkspaceBlock<T> = WorkspaceGroup<T> | SingleWorkspace<T>;

/**
 * L'elenco raccolto in gruppi, ciascuno al posto del suo primo membro. `shown` sono i workspace che passano ricerca
 * e filtri: gli altri non si elencano, e un gruppo senza risultati sparisce.
 */
export function workspaceBlocks<T extends Groupable>(
  workspaces: readonly T[],
  shown: readonly T[] = workspaces,
): WorkspaceBlock<T>[] {
  const visible = new Set(shown.map((ws) => ws.id));
  const groups = new Map<string, { block: WorkspaceGroup<T>; members: T[]; shown: T[] }>();
  const blocks: WorkspaceBlock<T>[] = [];
  for (const ws of workspaces) {
    const key = groupKeyOf(ws);
    if (key === null) {
      if (visible.has(ws.id)) blocks.push({ kind: "workspace", ws });
      continue;
    }
    let group = groups.get(key);
    if (!group) {
      const lists = { members: [] as T[], shown: [] as T[] };
      const block: WorkspaceGroup<T> = { kind: "group", key, name: cleanGroupName(ws.group ?? ""), ...lists };
      group = { block, ...lists };
      groups.set(key, group);
      blocks.push(block);
    }
    group.members.push(ws);
    if (visible.has(ws.id)) group.shown.push(ws);
  }
  return blocks.filter((block) => block.kind === "workspace" || block.shown.length > 0);
}

/** I gruppi dell'elenco, nel loro ordine. */
export const groupsIn = <T>(blocks: readonly WorkspaceBlock<T>[]): WorkspaceGroup<T>[] =>
  blocks.filter((block) => block.kind === "group");

/** I workspace senza gruppo, nel loro ordine. */
export const ungroupedIn = <T>(blocks: readonly WorkspaceBlock<T>[]): T[] =>
  blocks.flatMap((block) => (block.kind === "workspace" ? [block.ws] : []));

/** I workspace elencati, nell'ordine in cui si vedono. */
export const listedIn = <T>(blocks: readonly WorkspaceBlock<T>[]): T[] =>
  blocks.flatMap((block) => (block.kind === "workspace" ? [block.ws] : block.shown));

/** Le chiavi dei gruppi che questi workspace tengono in vita. */
export const groupKeys = (workspaces: readonly Groupable[]): Set<string> =>
  new Set(workspaces.map(groupKeyOf).filter((key) => key !== null));

/** Nome del gruppo esistente che corrisponde a quello scritto, `null` se è un nome nuovo. */
export function existingGroupName(workspaces: readonly Groupable[], name: string): string | null {
  const key = groupKey(name);
  const member = key ? workspaces.find((ws) => groupKeyOf(ws) === key) : undefined;
  return member ? cleanGroupName(member.group ?? "") : null;
}

/** Scelte fatte a mano nel dialogo "Nuovo gruppo": workspace → incluso o no. */
export type GroupChoices = Readonly<Record<string, boolean>>;

/**
 * I workspace da includere in un gruppo nuovo: quelli il cui nome inizia con il testo scritto, senza badare a
 * maiuscole e accenti, tranne dove l'utente ha scelto a mano.
 */
export function chosenForGroup<T extends { id: string; name: string }>(
  workspaces: readonly T[],
  name: string,
  choices: GroupChoices,
): T[] {
  const prefix = normalizeSearch(cleanGroupName(name));
  return workspaces.filter((ws) => choices[ws.id] ?? (prefix !== "" && normalizeSearch(ws.name).startsWith(prefix)));
}
