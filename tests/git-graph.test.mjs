import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { MAX_GRAPH_LANES, clampLane, computeGraph, graphLaneCount } from "../src/lib/gitGraph.ts";

const c = (hash, ...parents) => ({ hash, parents });
const shape = (rows) => rows.map((r) => [r.lane, r.lineAbove, r.outgoing, r.passing]);

describe("gitGraph: computeGraph", () => {
  it("lista vuota: nessuna riga", () => {
    assert.deepEqual(computeGraph([]), []);
  });

  it("storia lineare: una sola corsia, linea sopra e sotto", () => {
    const rows = computeGraph([c("c", "b"), c("b", "a"), c("a")]);
    assert.deepEqual(shape(rows), [
      [0, false, [0], []],
      [0, true, [0], []],
      [0, true, [], []],
    ]);
    assert.equal(graphLaneCount(rows), 1);
  });

  it("ramo che si innesta: il commit di un altro ramo apre una corsia e la base le riunisce", () => {
    // x e m hanno lo stesso genitore b.
    const rows = computeGraph([c("x", "b"), c("m", "b"), c("b", "a"), c("a")]);
    assert.equal(rows[0].lane, 0);
    assert.equal(rows[1].lane, 1, "m non ha linee sopra: nuova corsia");
    assert.deepEqual(rows[1].passing, [0], "la corsia di x lo attraversa");
    assert.deepEqual(rows[1].outgoing, [0], "b e' gia' atteso da x sulla corsia 0");
    assert.equal(rows[2].lane, 0);
    assert.equal(rows[2].lineAbove, true);
    assert.equal(graphLaneCount(rows), 2);
  });

  it("merge: il secondo genitore apre una corsia che parte dal commit", () => {
    const rows = computeGraph([c("m", "a", "s"), c("s", "a"), c("a")]);
    assert.deepEqual(rows[0].outgoing, [0, 1]);
    assert.equal(rows[1].lane, 1);
    assert.equal(rows[1].lineAbove, true);
    assert.deepEqual(rows[1].passing, [0]);
    assert.deepEqual(rows[1].outgoing, [0], "s si ricongiunge ad a sulla corsia 0");
    assert.equal(rows[2].lane, 0);
  });

  it("la punta di un ramo non ha linea sopra", () => {
    const rows = computeGraph([c("x", "b"), c("m", "b"), c("b")]);
    assert.equal(rows[0].lineAbove, false);
    assert.equal(rows[1].lineAbove, false);
    assert.equal(rows[2].lineAbove, true);
  });

  it("genitori duplicati: nessun errore", () => {
    assert.deepEqual(computeGraph([c("m", "a", "a")])[0].outgoing, [0, 0]);
  });

  it("genitore non presente nella lista: la corsia resta aperta", () => {
    assert.deepEqual(computeGraph([c("b", "missing")])[0].outgoing, [0]);
  });

  it("aggiungere una pagina in coda non cambia le righe gia' calcolate", () => {
    const first = [c("c", "b"), c("b", "a")];
    const more = [...first, c("a", "z"), c("z")];
    assert.deepEqual(computeGraph(more).slice(0, 2), computeGraph(first));
  });

  it("le corsie liberate sono riutilizzate da un ramo successivo", () => {
    const rows = computeGraph([c("m", "a", "s"), c("s", "a"), c("a"), c("n", "q"), c("q")]);
    assert.equal(rows[3].lane, 0);
    assert.equal(rows[3].width, 1);
  });
});

describe("gitGraph: corsie disegnate", () => {
  it("clampLane tiene le corsie nel massimo", () => {
    assert.equal(clampLane(0), 0);
    assert.equal(clampLane(MAX_GRAPH_LANES + 3), MAX_GRAPH_LANES - 1);
  });

  it("graphLaneCount e' limitato e mai sotto uno", () => {
    assert.equal(graphLaneCount([]), 1);
    assert.equal(graphLaneCount([{ width: 99 }]), MAX_GRAPH_LANES);
  });
});
