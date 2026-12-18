import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { MIN_PANE_HEIGHT, MIN_PANE_WIDTH, dashboardGrid, followScroll, spanOf } from "../src/lib/dashboardGrid.ts";
import { gridRects } from "../src/lib/layout.ts";

/** L'area della griglia con la finestra a 1280 e a 2560 pixel (sidebar di 264). */
const SMALL = { width: 1010, height: 690 };
const LARGE = { width: 2290, height: 1290 };

describe("dashboard: griglia", () => {
  it("pochi terminali riempiono tutta l'area, senza scorrere", () => {
    const one = dashboardGrid(1, SMALL);
    assert.deepEqual(one.rects, [{ left: 0, top: 0, width: 100, height: 100 }]);
    assert.equal(one.height, null);
    const four = dashboardGrid(4, LARGE);
    assert.deepEqual([four.cols, four.rows, four.height], [2, 2, null]);
    assert.deepEqual(four.rects, gridRects(4));
  });

  it("ogni riquadro conserva la misura minima e la pagina si allunga", () => {
    for (const viewport of [SMALL, LARGE]) {
      for (const count of [1, 2, 3, 4, 5, 9, 20, 41]) {
        const { cols, rows, rects, height } = dashboardGrid(count, viewport);
        const label = `${count} terminali a ${viewport.width}px`;
        assert.equal(rects.length, count, label);
        assert.ok(cols * rows >= count, label);
        assert.ok(viewport.width / cols >= MIN_PANE_WIDTH, `${label}: larghezza`);
        assert.ok((height ?? viewport.height) / rows >= MIN_PANE_HEIGHT, `${label}: altezza`);
      }
    }
  });

  it("le colonne sono quante ne stanno: una a 1280, tre a 2560", () => {
    assert.deepEqual([dashboardGrid(20, SMALL).cols, dashboardGrid(20, SMALL).height], [1, 20 * MIN_PANE_HEIGHT]);
    assert.deepEqual([dashboardGrid(20, LARGE).cols, dashboardGrid(20, LARGE).height], [3, 7 * MIN_PANE_HEIGHT]);
  });

  it("in un'area larga e bassa si aggiungono colonne prima di scorrere", () => {
    const wide = { width: 6 * MIN_PANE_WIDTH + 100, height: 2 * MIN_PANE_HEIGHT };
    assert.deepEqual([dashboardGrid(12, wide).cols, dashboardGrid(12, wide).height], [6, null]);
    assert.equal(dashboardGrid(3, { ...wide, height: 100 }).cols, 3, "mai più colonne che terminali");
  });

  it("un'area più stretta del minimo tiene una colonna a tutta larghezza", () => {
    const { cols, rects } = dashboardGrid(3, { width: 300, height: 900 });
    assert.equal(cols, 1);
    assert.ok(rects.every((r) => r.left === 0 && r.width === 100));
  });

  it("l'ultima riga incompleta si allarga", () => {
    const { rects } = dashboardGrid(5, LARGE);
    assert.deepEqual(
      rects.slice(3).map((r) => r.width),
      [50, 50],
    );
  });

  it("nessun terminale, o area non ancora misurata", () => {
    assert.deepEqual(dashboardGrid(0, LARGE), { cols: 0, rows: 0, rects: [], height: null });
    assert.deepEqual(dashboardGrid(4, null).rects, gridRects(4));
    assert.equal(dashboardGrid(40, null).height, null);
  });
});

describe("dashboard: scorrimento al cambio della griglia", () => {
  const VIEW = 600;
  const at = (top, height = 300) => ({ top, height });

  it("il riquadro con la tastiera resta fermo sullo schermo se la griglia si sposta", () => {
    // Un terminale aperto prima spinge il riquadro di una riga: la pagina lo segue.
    assert.equal(followScroll(at(900), at(1200), 800, VIEW), 1100);
    assert.equal(followScroll(at(1200), at(900), 1100, VIEW), 800);
  });

  it("stessa posizione: la pagina non si muove, anche se il riquadro si vede a metà", () => {
    assert.equal(followScroll(at(900), at(900), 1000, VIEW), 1000);
  });

  it("un riquadro già fuori vista non trascina la pagina", () => {
    assert.equal(followScroll(at(0), at(300), 1500, VIEW), 1500);
  });

  it("senza una posizione precedente lo porta in vista scorrendo il meno possibile", () => {
    assert.equal(followScroll(null, at(900), 0, VIEW), 600, "dal basso");
    assert.equal(followScroll(null, at(0), 1500, VIEW), 0, "dall'alto");
    assert.equal(followScroll(null, at(900), 700, VIEW), 700, "già in vista");
    assert.equal(followScroll(null, at(900, 800), 0, VIEW), 900, "più alto dell'area: se ne vede la cima");
  });

  it("il rettangolo in percentuale diventa pixel del contenuto", () => {
    assert.deepEqual(spanOf({ left: 0, top: 25, width: 50, height: 25 }, 2000), { top: 500, height: 500 });
  });
});
