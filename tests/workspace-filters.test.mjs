import { describe, it } from "node:test";
import assert from "node:assert/strict";
import {
  ACTIVE_FILTER_LABEL,
  NO_FILTERS,
  NO_USER_FILTER_LABEL,
  activeFilters,
  isNarrowed,
  missingUsers,
  noShownWorkspace,
  shownWorkspaces,
  toggleUser,
} from "../src/lib/workspaceFilters.ts";
import { groupsIn, ungroupedIn, workspaceBlocks } from "../src/lib/workspaceGroups.ts";
import { groupRowId, planMove } from "../src/lib/workspaceOrder.ts";

const NOW = 1_800_000_000_000;
const MINUTE = 60_000;
const HOUR = 60 * MINUTE;
const ACTIVE = { ...NO_FILTERS, active: true };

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

const HOME = { name: "octo-home", verified: true };
const WORK = { name: "octo-work", verified: true };
const NAMED = { name: "Octo Cat", verified: false };
/** "ignoto" non è ancora stato letto, "vecchio" non ha nessun utente. */
const USERS = { appena: [HOME], fermo: [WORK], lavora: [HOME, WORK], vecchio: [], recente: [NAMED] };
const KNOWN = [HOME, WORK, NAMED];

const data = (now = NOW) => ({ signals: SIGNALS, users: USERS, now });
const shown = (query, filters, now) => shownWorkspaces(WORKSPACES, query, filters, data(now)).map((w) => w.id);
const of = (...users) => ({ ...NO_FILTERS, users });

describe("filtri dei workspace", () => {
  it("senza testo né filtri restituisce lo stesso elenco", () => {
    assert.equal(shownWorkspaces(WORKSPACES, " ", NO_FILTERS, data()), WORKSPACES);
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
    assert.equal(noShownWorkspace(" xyz ", NO_FILTERS, KNOWN), "Nessun workspace per “xyz”.");
    assert.equal(noShownWorkspace("", ACTIVE, KNOWN), "Nessun workspace al lavoro o finito da poco.");
    assert.equal(noShownWorkspace(" xyz ", ACTIVE, KNOWN), "Nessun workspace al lavoro o finito da poco per “xyz”.");
  });

  it("riordinare con il filtro attivo sposta solo la riga trascinata, non i workspace nascosti", () => {
    const all = WORKSPACES.map((w) => w.id);
    const visible = shown("", ACTIVE);
    const next = planMove(WORKSPACES, "recente", { id: "appena", pos: "before" }).ids;
    assert.deepEqual(next, ["recente", "appena", "fermo", "lavora", "vecchio", "ignoto"]);
    const hidden = (ids) => ids.filter((id) => !visible.includes(id));
    assert.deepEqual(hidden(next), hidden(all));
  });

  it("con il filtro attivo anche i membri nascosti di un gruppo tengono posto e gruppo", () => {
    const grouped = WORKSPACES.map((w) => (["fermo", "lavora"].includes(w.id) ? { ...w, group: "Alfa" } : w));
    const alfa = groupRowId("alfa");
    // "fermo" è nascosto: si rilascia accanto a "lavora", l'unico membro visibile.
    assert.deepEqual(planMove(grouped, "recente", { id: "lavora", pos: "before" }), {
      ids: ["appena", "fermo", "recente", "lavora", "vecchio", "ignoto"],
      regroup: { id: "recente", group: "Alfa" },
    });
    assert.deepEqual(planMove(grouped, alfa, { id: "recente", pos: "after" }), {
      ids: ["appena", "vecchio", "recente", "fermo", "lavora", "ignoto"],
      regroup: null,
    });
  });

  it("la ricerca trova anche il nome del gruppo", () => {
    const grouped = WORKSPACES.map((w) => (w.id === "recente" ? { ...w, group: "Città Alfa" } : w));
    const found = (query) => shownWorkspaces(grouped, query, NO_FILTERS, data()).map((w) => w.id);
    assert.deepEqual(found("citta"), ["recente"]);
    assert.deepEqual(found("alfa gest"), ["recente"]);
  });

  it("l'elenco è ristretto con un testo cercato o un filtro qualsiasi", () => {
    assert.equal(isNarrowed("  ", NO_FILTERS), false);
    assert.equal(isNarrowed("x", NO_FILTERS), true);
    for (const filters of [ACTIVE, of(HOME), { ...NO_FILTERS, noUser: true }]) {
      assert.equal(isNarrowed("", filters), true);
    }
  });
});

describe("ricerca e filtri nei gruppi", () => {
  const GROUPS = { appena: "Clienti Nord", fermo: "clienti  nord", recente: "Clienti Nord", lavora: "Interni" };
  const grouped = WORKSPACES.map((w) => (GROUPS[w.id] ? { ...w, group: GROUPS[w.id] } : w));
  const ids = (list) => list.map((w) => w.id);
  /** Ciò che si elenca: i workspace di ogni gruppo rimasto e quelli senza gruppo. */
  const listed = (query, filters = NO_FILTERS) => {
    const blocks = workspaceBlocks(grouped, shownWorkspaces(grouped, query, filters, data()));
    const groups = Object.fromEntries(groupsIn(blocks).map((g) => [g.key, ids(g.shown)]));
    return { groups, others: ids(ungroupedIn(blocks)) };
  };

  it("il nome del gruppo elenca tutti i suoi workspace, comunque sia scritto", () => {
    const all = { groups: { "clienti nord": ["appena", "fermo", "recente"] }, others: [] };
    assert.deepEqual(listed("clienti nord"), all);
    assert.deepEqual(listed("CLIENTI"), all);
  });

  it("il nome di un workspace elenca solo quello, dentro il suo gruppo", () => {
    assert.deepEqual(listed("gestionale"), { groups: { "clienti nord": ["recente"] }, others: [] });
    assert.deepEqual(listed("quattro"), { groups: {}, others: ["vecchio"] });
  });

  it("un filtro elenca in ogni gruppo solo i workspace che corrispondono", () => {
    assert.deepEqual(listed("", ACTIVE), {
      groups: { "clienti nord": ["appena", "recente"], interni: ["lavora"] },
      others: [],
    });
    assert.deepEqual(listed("", of(WORK)), { groups: { "clienti nord": ["fermo"], interni: ["lavora"] }, others: [] });
  });

  it("filtro e testo si combinano, anche quando il testo è il nome del gruppo", () => {
    assert.deepEqual(listed("clienti", ACTIVE), { groups: { "clienti nord": ["appena", "recente"] }, others: [] });
    assert.deepEqual(listed("clienti uno", ACTIVE), { groups: { "clienti nord": ["appena"] }, others: [] });
    assert.deepEqual(listed("interni", of(NAMED)), { groups: {}, others: [] });
  });
});

describe("filtro per utente", () => {
  it("tiene i workspace di almeno uno degli utenti scelti", () => {
    assert.deepEqual(shown("", of(HOME)), ["appena", "lavora"]);
    assert.deepEqual(shown("", of(HOME, NAMED)), ["appena", "lavora", "recente"]);
    assert.deepEqual(shown("", of({ name: "OCTO-Home", verified: true })), ["appena", "lavora"]);
  });

  it("un'identità git non è il login con lo stesso nome", () => {
    assert.deepEqual(shown("", of({ name: "octo-home", verified: false })), []);
  });

  it("senza utente: solo i workspace letti e vuoti, anche insieme a un utente", () => {
    assert.deepEqual(shown("", { ...NO_FILTERS, noUser: true }), ["vecchio"]);
    assert.deepEqual(shown("", { ...of(WORK), noUser: true }), ["fermo", "lavora", "vecchio"]);
  });

  it("si combina con il filtro per attività e con la ricerca", () => {
    assert.deepEqual(shown("", { ...of(WORK), active: true }), ["lavora"]);
    assert.deepEqual(shown("uno", of(HOME)), ["appena"]);
    assert.deepEqual(shown("uno", { ...of(WORK), active: true }), []);
  });

  it("la ricerca trova anche il nome dell'utente, come si vede", () => {
    assert.deepEqual(shown("octo-work", NO_FILTERS), ["fermo", "lavora"]);
    assert.deepEqual(shown("@OCTO-home", NO_FILTERS), ["appena", "lavora"]);
    assert.deepEqual(shown("cat gest", NO_FILTERS), ["recente"]);
  });

  it("scegliere un utente già scelto lo toglie, e gli altri filtri restano", () => {
    const one = toggleUser(ACTIVE, HOME);
    assert.deepEqual(one, { active: true, users: [HOME], noUser: false });
    assert.deepEqual(toggleUser(toggleUser(one, WORK), { name: "Octo-Home", verified: true }).users, [WORK]);
  });

  it("elenca i filtri accesi, ciascuno con i filtri che restano togliendolo", () => {
    assert.deepEqual(activeFilters(NO_FILTERS), []);
    const filters = { active: true, users: [HOME, NAMED], noUser: true };
    const list = activeFilters(filters);
    assert.deepEqual(
      list.map((f) => f.label),
      [ACTIVE_FILTER_LABEL, "@octo-home", "Octo Cat", NO_USER_FILTER_LABEL],
    );
    assert.deepEqual(list[0].without, { ...filters, active: false });
    assert.deepEqual(list[1].without, { ...filters, users: [NAMED] });
    assert.deepEqual(list[3].without, { ...filters, noUser: false });
  });

  it("un login e un nome git che si leggono uguali hanno chiavi diverse", () => {
    const keys = activeFilters(of(HOME, { name: "@octo-home", verified: false })).map((f) => f.key);
    assert.equal(new Set(keys).size, 2);
  });

  it("il messaggio a elenco vuoto nomina gli utenti scelti", () => {
    assert.equal(noShownWorkspace("x", of(HOME, NAMED), KNOWN), "Nessun workspace di @octo-home o Octo Cat per “x”.");
    assert.equal(
      noShownWorkspace("", { active: true, users: [HOME], noUser: true }, KNOWN),
      "Nessun workspace al lavoro o finito da poco di @octo-home o senza utente.",
    );
  });

  it("un utente scelto che non c'è più è spiegato, con il modo di rivedere gli altri", () => {
    const gone = { name: "octo-old", verified: true };
    assert.deepEqual(missingUsers(of(HOME, gone), KNOWN), [gone]);
    assert.deepEqual(shown("", of(gone)), []);
    assert.equal(
      noShownWorkspace("", of(gone), KNOWN),
      "Nessun workspace di @octo-old. @octo-old non compare più in nessun workspace: togli il filtro per rivedere gli altri.",
    );
    assert.match(noShownWorkspace("", of(gone, HOME), []), /@octo-old e @octo-home non compaiono più/);
  });
});
