import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { NO_FILTERS, noShownWorkspace, shownWorkspaces } from "../src/lib/workspaceFilters.ts";
import { dropOrder } from "../src/lib/workspaceOrder.ts";

const NOW = 1_800_000_000_000;
const MINUTE = 60_000;
const HOUR = 60 * MINUTE;
const ACTIVE = { active: true };

const ws = (id, name) => ({ id, name, path: `/home/user/${id}` });
const WORKSPACES = [
  ws("appena", "Sito Uno"),
  ws("fermo", "Sito Due"),
  ws("lavora", "Sito Tre"),
  ws("vecchio", "Sito Quattro"),
  ws("recente", "Gestionale"),
  ws("ignoto", "Sito Cinque"),
];
/** "ignoto" non ha segnali: un workspace appena aggiunto. */
const SIGNALS = {
  appena: { working: false, finishedAt: NOW - MINUTE },
  fermo: { working: false, finishedAt: null },
  lavora: { working: true, finishedAt: null },
  vecchio: { working: false, finishedAt: NOW - 25 * HOUR },
  recente: { working: false, finishedAt: NOW - 3 * HOUR },
};

const shown = (query, filters, now = NOW) => shownWorkspaces(WORKSPACES, query, filters, SIGNALS, now).map((w) => w.id);

describe("filtri dei workspace", () => {
  it("senza testo né filtri restituisce lo stesso elenco", () => {
    assert.equal(shownWorkspaces(WORKSPACES, " ", NO_FILTERS, SIGNALS, NOW), WORKSPACES);
  });

  it("il filtro tiene i workspace con un pallino qualsiasi, nell'ordine dell'utente", () => {
    assert.deepEqual(shown("", ACTIVE), ["appena", "lavora", "recente"]);
  });

  it("si combina con la ricerca: servono entrambe le condizioni", () => {
    assert.deepEqual(shown("sito", NO_FILTERS), ["appena", "fermo", "lavora", "vecchio", "ignoto"]);
    assert.deepEqual(shown("sito", ACTIVE), ["appena", "lavora"]);
    assert.deepEqual(shown("due", ACTIVE), []);
  });

  it("allo scadere delle 24 ore il workspace esce dall'elenco filtrato", () => {
    assert.deepEqual(shown("", ACTIVE, NOW + 21 * HOUR - 1), ["appena", "lavora", "recente"]);
    assert.deepEqual(shown("", ACTIVE, NOW + 21 * HOUR), ["appena", "lavora"]);
  });

  it("il messaggio a elenco vuoto dice cosa lo svuota", () => {
    assert.equal(noShownWorkspace(" xyz ", NO_FILTERS), "Nessun workspace per “xyz”.");
    assert.equal(noShownWorkspace("", ACTIVE), "Nessun workspace al lavoro o finito da poco.");
    assert.equal(noShownWorkspace(" xyz ", ACTIVE), "Nessun workspace al lavoro o finito da poco per “xyz”.");
  });

  it("riordinare con il filtro attivo sposta solo la riga trascinata, non i workspace nascosti", () => {
    const all = WORKSPACES.map((w) => w.id);
    const visible = shown("", ACTIVE);
    const next = dropOrder(all, "recente", "appena", "before");
    assert.deepEqual(next, ["recente", "appena", "fermo", "lavora", "vecchio", "ignoto"]);
    const hidden = (ids) => ids.filter((id) => !visible.includes(id));
    assert.deepEqual(hidden(next), hidden(all));
  });
});
