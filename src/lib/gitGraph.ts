// Mini-grafo dei commit: calcolo delle corsie (lane) dai genitori. Funzione
// pura a zero dipendenze, testata con `node --test`; il disegno (SVG) sta in
// `components/git/CommitGraph.tsx`.
//
// Ogni commit occupa una riga. Una corsia e' una colonna verticale che
// "aspetta" un commit (il genitore di chi sta sopra). Una riga dice quali
// corsie la attraversano, se una linea arriva al commit dall'alto e dove
// vanno le linee che partono da lui verso i suoi genitori.

import type { GitCommit } from "../bindings/GitCommit.ts";

export interface GraphRow {
  /** Corsia del commit. */
  lane: number;
  /** Corsie che attraversano la riga da cima a fondo senza toccare il commit. */
  passing: number[];
  /** Una linea arriva al commit dall'alto: qualcuno sopra lo aspettava. Falso per la punta di un ramo. */
  lineAbove: boolean;
  /**
   * Corsie dove arrivano le linee che partono dal commit verso il basso, una per genitore: la sua
   * per il primo genitore, un'altra per gli altri o per un genitore gia' atteso da un ramo vicino
   * (li' la linea curva e si ricongiunge).
   */
  outgoing: number[];
  /** Numero di corsie occupate nella riga (larghezza minima del disegno). */
  width: number;
}

type Slot = string | null;

const firstFree = (slots: Slot[]): number => {
  const free = slots.indexOf(null);
  return free === -1 ? slots.length : free;
};

function trimTrailingFree(slots: Slot[]): void {
  while (slots.length > 0 && slots[slots.length - 1] === null) slots.pop();
}

/**
 * Corsie di una lista di commit, dal piu' recente. Una riga dipende solo da
 * quelle sopra: aggiungere una pagina in coda non cambia le righe gia' calcolate.
 * I genitori che non compaiono nella lista (altra pagina, storia tagliata)
 * restano corsie aperte fino in fondo.
 */
export function computeGraph(commits: readonly Pick<GitCommit, "hash" | "parents">[]): GraphRow[] {
  const slots: Slot[] = [];
  return commits.map((commit) => {
    const waiting = slots.indexOf(commit.hash);
    const lineAbove = waiting !== -1;
    const lane = lineAbove ? waiting : firstFree(slots);
    // La punta di un ramo occupa la sua corsia da subito: conta nella larghezza della riga.
    if (!lineAbove) slots[lane] = commit.hash;

    const passing = slots.flatMap((hash, l) => (hash !== null && hash !== commit.hash ? [l] : []));
    const width = slots.length;

    // La corsia che aspettava questo commit si libera; poi i genitori la riempiono.
    slots[lane] = null;

    const outgoing: number[] = [];
    commit.parents.forEach((parent, index) => {
      const existing = slots.indexOf(parent);
      if (existing !== -1) {
        outgoing.push(existing);
        return;
      }
      const target = index === 0 ? lane : firstFree(slots);
      slots[target] = parent;
      outgoing.push(target);
    });

    trimTrailingFree(slots);
    return { lane, passing, lineAbove, outgoing, width: Math.max(width, slots.length, lane + 1) };
  });
}

/** Corsie massime disegnate: oltre, le piu' lontane si sovrappongono all'ultima (il pannello e' stretto). */
export const MAX_GRAPH_LANES = 5;

export const clampLane = (lane: number): number => Math.min(lane, MAX_GRAPH_LANES - 1);

/** Larghezza del grafo di una lista: il massimo delle righe, al massimo `MAX_GRAPH_LANES`. */
export function graphLaneCount(rows: readonly GraphRow[]): number {
  return Math.min(
    MAX_GRAPH_LANES,
    rows.reduce((max, r) => Math.max(max, r.width), 1),
  );
}
