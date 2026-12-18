// Il riquadro del terminale sotto la chat e cio' che si legge dal terminale.
import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { createTerminalPeekStore, isAnswering, peekOf } from "../src/stores/terminalPeek.ts";
import { createPaneHandles, screenLines } from "../src/lib/terminalScreen.ts";
import { createRuntimeStore, statusOf } from "../src/stores/tabRuntime.ts";

const peek = (store) => peekOf(store.getState(), "t");

describe("riquadro del terminale", () => {
  it("si apre quando comincia un'attesa e si chiude quando finisce", () => {
    const store = createTerminalPeekStore();
    store.waiting("t", true);
    assert.equal(peek(store).open, true);
    store.waiting("t", false);
    assert.equal(peek(store).open, false);
    assert.deepEqual(store.getState(), {}, "un tab senza nulla da ricordare non lascia voci");
  });

  it("chiuso a mano durante l'attesa resta chiuso fino alla prossima", () => {
    const store = createTerminalPeekStore();
    store.waiting("t", true);
    store.toggle("t", false);
    store.waiting("t", true);
    assert.equal(peek(store).open, false);
    store.waiting("t", false);
    store.waiting("t", true);
    assert.equal(peek(store).open, true);
  });

  it("aperto a mano resta aperto senza un'attesa", () => {
    const store = createTerminalPeekStore();
    store.toggle("t", true);
    store.typed("t", false);
    store.settled("t");
    assert.equal(peek(store).open, true);
    assert.equal(isAnswering(peek(store)), false);
  });

  it("il primo tasto di una risposta non lo chiude: lo chiude l'agente che riprende", () => {
    const store = createTerminalPeekStore();
    store.waiting("t", true);
    store.typed("t", true);
    store.waiting("t", false);
    store.typed("t", false);
    assert.deepEqual([peek(store).open, isAnswering(peek(store))], [true, true]);
    store.settled("t");
    assert.equal(peek(store).open, false);
  });

  it("i tasti con il riquadro chiuso non contano, e chiuderlo finisce la risposta", () => {
    const store = createTerminalPeekStore();
    store.typed("t", true);
    assert.deepEqual(store.getState(), {});
    store.waiting("t", true);
    store.typed("t", true);
    store.waiting("t", false);
    store.toggle("t", false);
    assert.equal(isAnswering(peek(store)), false);
    store.waiting("t", true);
    store.forget("t");
    assert.deepEqual(store.getState(), {});
  });
});

describe("stato di un avvio fermo", () => {
  it("il tab chiede attenzione finche' l'attesa dura", () => {
    const store = createRuntimeStore();
    store.setStartup("t", { kind: "waiting", dialog: null });
    assert.equal(store.get("t"), undefined, "un tab chiuso non rinasce");
    store.seed("t");
    store.setStartup("t", { kind: "waiting", dialog: null });
    assert.equal(statusOf(store.get("t")).tone, "attention");
    store.setStartup("t", undefined);
    assert.equal(statusOf(store.get("t")).tone, "idle");
    assert.deepEqual(store.get("t"), { busy: false });
  });
});

describe("schermo del terminale", () => {
  const buffer = (lines, baseY, cursorY) => ({
    baseY,
    cursorY,
    length: lines.length,
    getLine: (y) => ({ translateToString: () => lines[y] }),
  });

  it("parte dalla riga dell'avvio, senza la cronologia e le righe vuote in fondo", () => {
    const lines = ["storia", "PS> agente", "", "dialogo", "", ""];
    assert.deepEqual(screenLines(buffer(lines, 0, 3), 1), ["PS> agente", "", "dialogo"]);
    assert.deepEqual(screenLines(buffer(lines, 3, 0), 1), ["PS> agente", "", "dialogo"], "anche se e' scorsa via");
  });

  it("vale lo schermo se e' stato ripulito o se la riga non c'e' piu'", () => {
    const lines = ["storia", "dialogo", "voce"];
    for (const launch of [2, -1, null]) {
      assert.deepEqual(screenLines(buffer(lines, 1, 0), launch), ["dialogo", "voce"], String(launch));
    }
  });

  it("di un output lungo si leggono le ultime righe", () => {
    const lines = Array.from({ length: 500 }, (_, i) => `r${i}`);
    const read = screenLines(buffer(lines, 470, 29), 0);
    assert.deepEqual([read.length, read[0], read.at(-1)], [200, "r300", "r499"]);
  });
});

describe("pannelli montati", () => {
  it("ogni parte toglie solo cio' che ha registrato", () => {
    const panes = createPaneHandles();
    const offTerminal = panes.register("t", { focusTerminal: () => "terminale" });
    const offOld = panes.register("t", { focusComposer: () => "vecchio" });
    panes.register("t", { focusComposer: () => "nuovo" });
    offOld();
    assert.equal(panes.of("t").focusComposer(), "nuovo");
    offTerminal();
    assert.equal(panes.of("t").focusTerminal, undefined);
    assert.deepEqual(panes.of("altro"), {});
  });
});
