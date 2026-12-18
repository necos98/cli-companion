import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { createTurnEndsStore, endsManualTurn, forgotten, recorded } from "../src/stores/turnEnds.ts";

describe("turnEnds: quali eventi contano", () => {
  it("solo la fine del turno, e solo nelle sessioni manuali", () => {
    assert.equal(endsManualTurn("finished", undefined), true);
    assert.equal(endsManualTurn("finished", false), true);
    assert.equal(endsManualTurn("finished", true), false);
    for (const event of ["session-start", "session-end", "needs-input", "test"]) {
      assert.equal(endsManualTurn(event, false), false, event);
    }
  });
});

describe("turnEnds: transizioni", () => {
  it("tiene la fine più recente di ogni workspace", () => {
    const s = recorded(recorded({}, "a", 10), "b", 5);
    assert.deepEqual(recorded(s, "a", 20), { a: 20, b: 5 });
  });

  it("una fine più vecchia o uguale: stesso stato", () => {
    const s = recorded({}, "a", 10);
    assert.equal(recorded(s, "a", 10), s);
    assert.equal(recorded(s, "a", 9), s);
  });

  it("forgotten toglie solo quel workspace; sconosciuto = stesso stato", () => {
    const s = { a: 1, b: 2 };
    assert.deepEqual(forgotten(s, "a"), { b: 2 });
    assert.equal(forgotten(s, "x"), s);
  });

  it("l'archivio notifica solo se cambia qualcosa", () => {
    const store = createTurnEndsStore();
    let calls = 0;
    store.subscribe(() => calls++);
    store.record("a", 10);
    store.record("a", 10);
    store.forget("x");
    assert.equal(calls, 1);
    assert.deepEqual(store.getState(), { a: 10 });
    store.forget("a");
    assert.deepEqual(store.getState(), {});
  });
});
