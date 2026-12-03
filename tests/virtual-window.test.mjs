import { describe, it } from "node:test";
import assert from "node:assert/strict";
import {
  activeDescendantId,
  isRendered,
  nearBottom,
  nextListIndex,
  scrollTopToReveal,
  windowRange,
} from "../src/lib/virtualWindow.ts";

const input = (extra) => ({ scrollTop: 0, viewportHeight: 100, rowHeight: 20, count: 1000, overscan: 2, ...extra });

describe("virtualWindow: windowRange", () => {
  it("in cima: le righe visibili piu' l'overscan sotto", () => {
    assert.deepEqual(windowRange(input({})), { start: 0, end: 7 });
  });

  it("a meta: overscan sopra e sotto", () => {
    assert.deepEqual(windowRange(input({ scrollTop: 400 })), { start: 18, end: 27 });
  });

  it("in fondo: mai oltre il numero di righe", () => {
    assert.deepEqual(windowRange(input({ scrollTop: 100_000, count: 50 })), { start: 50, end: 50 });
    assert.equal(windowRange(input({ scrollTop: 19 * 20, count: 20 })).end, 20);
  });

  it("lista vuota o altezza di riga non valida: niente righe", () => {
    assert.deepEqual(windowRange(input({ count: 0 })), { start: 0, end: 0 });
    assert.deepEqual(windowRange(input({ rowHeight: 0 })), { start: 0, end: 0 });
  });

  it("scroll negativo (rimbalzo) e viewport nulla restano validi", () => {
    assert.equal(windowRange(input({ scrollTop: -50 })).start, 0);
    const { start, end } = windowRange(input({ viewportHeight: 0, overscan: 0 }));
    assert.ok(end > start, "almeno una riga");
  });
});

describe("virtualWindow: scrollTopToReveal", () => {
  it("riga gia' visibile: nessuno scroll", () => {
    assert.equal(scrollTopToReveal(2, 0, 100, 20), 0);
  });

  it("riga sopra: allinea in alto", () => {
    assert.equal(scrollTopToReveal(1, 200, 100, 20), 20);
  });

  it("riga sotto: allinea in basso", () => {
    assert.equal(scrollTopToReveal(10, 0, 100, 20), 120);
  });
});

describe("virtualWindow: nearBottom", () => {
  it("vicino e lontano dal fondo", () => {
    assert.equal(nearBottom(900, 100, 1050, 100), true);
    assert.equal(nearBottom(0, 100, 1050, 100), false);
    assert.equal(nearBottom(0, 100, 50, 100), true, "lista piu' corta della vista");
  });
});

describe("virtualWindow: nextListIndex", () => {
  it("frecce, Home e End restano dentro la lista", () => {
    assert.equal(nextListIndex(10, 3, "ArrowDown", 5), 4);
    assert.equal(nextListIndex(10, 3, "ArrowUp", 5), 2);
    assert.equal(nextListIndex(10, 9, "ArrowDown", 5), 9);
    assert.equal(nextListIndex(10, 0, "ArrowUp", 5), 0);
    assert.equal(nextListIndex(10, 4, "Home", 5), 0);
    assert.equal(nextListIndex(10, 4, "End", 5), 9);
  });

  it("PageUp e PageDown saltano una pagina, sempre almeno una riga", () => {
    assert.equal(nextListIndex(100, 10, "PageDown", 6), 16);
    assert.equal(nextListIndex(100, 10, "PageUp", 6), 4);
    assert.equal(nextListIndex(100, 98, "PageDown", 6), 99);
    assert.equal(nextListIndex(100, 10, "PageDown", 0), 11);
  });

  it("altri tasti e lista vuota: nessuna navigazione", () => {
    assert.equal(nextListIndex(10, 3, "a", 5), null);
    assert.equal(nextListIndex(10, 3, "Enter", 5), null);
    assert.equal(nextListIndex(0, 0, "ArrowDown", 5), null);
  });
});

describe("virtualWindow: riga attiva disegnata", () => {
  const range = { start: 10, end: 20 };

  it("isRendered: dentro [start, end)", () => {
    assert.equal(isRendered(10, range), true);
    assert.equal(isRendered(19, range), true);
    assert.equal(isRendered(9, range), false);
    assert.equal(isRendered(20, range), false);
  });

  it("activeDescendantId: l'id solo per una riga disegnata", () => {
    assert.equal(activeDescendantId("lista", 12, range), "lista-12");
    assert.equal(activeDescendantId("lista", 0, range), undefined, "riga scorsa fuori dalla finestra");
    assert.equal(activeDescendantId("lista", 25, range), undefined);
    assert.equal(activeDescendantId("lista", -1, range), undefined, "nessuna riga attiva");
    assert.equal(activeDescendantId("lista", 0, { start: 0, end: 0 }), undefined, "lista vuota");
  });
});
