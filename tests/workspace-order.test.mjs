import { describe, it } from "node:test";
import assert from "node:assert/strict";
import {
  dropPositionAt,
  groupRowId,
  headerDropPositionAt,
  LIST_END_ROW_ID,
  moveItem,
  planMove,
} from "../src/lib/workspaceOrder.ts";

describe("moveItem", () => {
  it("sposta avanti e indietro", () => {
    assert.deepEqual(moveItem(["a", "b", "c", "d"], 0, 2), ["b", "c", "a", "d"]);
    assert.deepEqual(moveItem(["a", "b", "c", "d"], 3, 1), ["a", "d", "b", "c"]);
  });
  it("indici uguali o fuori range: stessa istanza", () => {
    const l = ["a", "b"];
    assert.equal(moveItem(l, 1, 1), l);
    assert.equal(moveItem(l, -1, 0), l);
    assert.equal(moveItem(l, 0, 5), l);
  });
});

const ALFA = groupRowId("alfa");
const BETA = groupRowId("beta");

/** "a b:Alfa" → due workspace, il secondo nel gruppo Alfa. */
const listOf = (text) =>
  text.split(" ").map((item) => {
    const [id, group] = item.split(":");
    return group ? { id, group } : { id };
  });

/** Esito di un rilascio: ordine e, dopo "→", il nuovo gruppo del workspace spostato. `null` = nulla da salvare. */
function drop(text, dragId, id, pos) {
  const move = planMove(listOf(text), dragId, { id, pos });
  if (move === null) return null;
  const regroup = move.regroup ? ` → ${move.regroup.id}:${move.regroup.group ?? "-"}` : "";
  return move.ids.join("") + regroup;
}

describe("planMove: senza gruppi", () => {
  it("prima / dopo il bersaglio", () => {
    assert.equal(drop("a b c d", "a", "c", "before"), "bacd");
    assert.equal(drop("a b c d", "a", "c", "after"), "bcad");
    assert.equal(drop("a b c d", "d", "a", "before"), "dabc");
    assert.equal(drop("a b c d", "b", "d", "after"), "acdb");
    assert.equal(drop("a b c d", "b", LIST_END_ROW_ID, "before"), "acdb");
  });

  it("posizione invariata o righe sconosciute: niente da salvare", () => {
    assert.equal(drop("a b c d", "b", "c", "before"), null);
    assert.equal(drop("a b c d", "b", "a", "after"), null);
    assert.equal(drop("a b c d", "b", "b", "after"), null);
    assert.equal(drop("a b c d", "x", "a", "before"), null);
    assert.equal(drop("a b c d", "a", "x", "before"), null);
    assert.equal(drop("a b c d", "d", LIST_END_ROW_ID, "before"), null);
    assert.equal(drop("a b", ALFA, "a", "before"), null);
  });
});

describe("planMove: un workspace dentro e fuori dai gruppi", () => {
  const LIST = "a b:Alfa c:Alfa d e:Beta";

  it("accanto a un membro entra nel suo gruppo, in quel punto", () => {
    assert.equal(drop(LIST, "d", "b", "after"), "abdce → d:Alfa");
    assert.equal(drop(LIST, "e", "b", "before"), "aebcd → e:Alfa");
  });

  it("sull'intestazione entra in fondo al gruppo", () => {
    assert.equal(drop(LIST, "a", ALFA, "inside"), "bcade → a:Alfa");
    assert.equal(drop(LIST, "b", ALFA, "inside"), null, "è già lì dentro");
  });

  it("accanto a un workspace sciolto, sopra un'intestazione o in fondo all'elenco esce dal gruppo", () => {
    assert.equal(drop(LIST, "b", "d", "after"), "acdbe → b:-");
    assert.equal(drop(LIST, "c", ALFA, "before"), "acbde → c:-");
    assert.equal(drop(LIST, "c", BETA, "before"), "abdce → c:-");
    assert.equal(drop(LIST, "b", LIST_END_ROW_ID, "before"), "acdeb → b:-");
  });

  it("cambia il gruppo anche quando l'ordine resta lo stesso", () => {
    assert.equal(drop(LIST, "a", "b", "before"), "abcde → a:Alfa");
    assert.equal(drop(LIST, "c", "d", "before"), "abcde → c:-");
    assert.equal(drop(LIST, "e", LIST_END_ROW_ID, "before"), "abcde → e:-");
  });

  it("dentro lo stesso gruppo cambia solo l'ordine", () => {
    assert.equal(drop(LIST, "c", "b", "before"), "acbde");
    assert.equal(drop(LIST, "b", "c", "before"), null);
  });

  it("l'unico membro esce dal proprio gruppo restando al suo posto", () => {
    assert.equal(drop("a b:Alfa c", "b", ALFA, "before"), "abc → b:-");
  });
});

describe("planMove: un gruppo intero", () => {
  const LIST = "a b:Alfa c:Alfa d e:Beta f:Beta";

  it("si sposta con tutti i suoi workspace, nel loro ordine", () => {
    assert.equal(drop(LIST, ALFA, "d", "after"), "adbcef");
    assert.equal(drop(LIST, BETA, "a", "before"), "efabcd");
    assert.equal(drop(LIST, ALFA, BETA, "after"), "adefbc");
    assert.equal(drop(LIST, BETA, ALFA, "before"), "aefbcd");
    assert.equal(drop(LIST, ALFA, LIST_END_ROW_ID, "before"), "adefbc");
  });

  it("non entra in un altro gruppo, nemmeno sopra un suo membro", () => {
    assert.equal(drop(LIST, ALFA, "e", "after"), "adefbc");
  });

  it("su se stesso o dove sta già: niente da salvare", () => {
    assert.equal(drop(LIST, ALFA, ALFA, "after"), null);
    assert.equal(drop(LIST, ALFA, "d", "before"), null);
    assert.equal(drop(LIST, ALFA, "a", "after"), null);
  });

  it("membri sparsi nell'elenco salvato tornano vicini, come si vedono", () => {
    assert.equal(drop("b:Alfa a c:Alfa d", ALFA, "a", "after"), "abcd");
    assert.equal(drop("b:Alfa a c:Alfa d", "d", "a", "before"), "bcda");
  });
});

describe("dropPositionAt", () => {
  it("metà superiore = prima, inferiore = dopo", () => {
    assert.equal(dropPositionAt(10, 0, 40), "before");
    assert.equal(dropPositionAt(30, 0, 40), "after");
  });
});

describe("headerDropPositionAt", () => {
  it("in alto sull'intestazione = prima del gruppo, sul resto = dentro", () => {
    assert.equal(headerDropPositionAt(105, 100, 30), "before");
    assert.equal(headerDropPositionAt(110, 100, 30), "inside");
    assert.equal(headerDropPositionAt(129, 100, 30), "inside");
  });
});
