import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { settingsWorkspaces } from "../src/lib/settingsWorkspaces.ts";
import { groupsIn } from "../src/lib/workspaceGroups.ts";
import { INITIAL_WORKSPACES, loaded, updated } from "../src/stores/workspaces.ts";

const ws = (name, group, id = name) => ({ id, name, archived: false, ...(group === undefined ? {} : { group }) });
const archived = (name, group, id) => ({ ...ws(name, group, id), archived: true });

const label = (w) => (w.id === w.name ? w.name : `${w.name}#${w.id}`);

/** Forma compatta: "Nome" per un workspace ("Nome#id" se l'id è diverso), ["Gruppo", ...membri] per un gruppo. */
const shape = (list) => {
  const { active, archived } = settingsWorkspaces(list);
  return {
    active: active.map((b) => (b.kind === "group" ? [b.name, ...b.shown.map(label)] : label(b.ws))),
    archived: archived.map(label),
  };
};

describe("workspace nelle impostazioni", () => {
  it("gruppi e workspace mescolati in ordine alfabetico, archiviati in coda", () => {
    const list = [
      ws("Lampo"),
      ws("Sito", "Freud"),
      archived("Zeta"),
      ws("Alfa"),
      ws("App", "Freud"),
      archived("Beta", "Freud"),
    ];
    assert.deepEqual(shape(list), { active: ["Alfa", ["Freud", "App", "Sito"], "Lampo"], archived: ["Beta", "Zeta"] });
  });

  it("non bada a maiuscole e accenti", () => {
    const list = [ws("zeta"), ws("Èlite"), ws("fari"), ws("Dado"), ws("eco"), ws("b", "àncora"), ws("Bar")];
    assert.deepEqual(shape(list).active, [["àncora", "b"], "Bar", "Dado", "eco", "Èlite", "fari", "zeta"]);
  });

  it("i numeri sono in ordine naturale, nei gruppi, nei loro membri e fra gli archiviati", () => {
    const list = [
      ws("sito 10"),
      ws("sito 2"),
      ws("v10", "Lotto 10"),
      ws("v2", "Lotto 10"),
      ws("x", "Lotto 9"),
      archived("old 10"),
      archived("old 9"),
    ];
    assert.deepEqual(shape(list), {
      active: [["Lotto 9", "x"], ["Lotto 10", "v2", "v10"], "sito 2", "sito 10"],
      archived: ["old 9", "old 10"],
    });
  });

  it("un gruppo di soli archiviati non compare fra gli attivi", () => {
    assert.deepEqual(shape([archived("b", "Alfa"), ws("c"), archived("a", "Alfa")]), {
      active: ["c"],
      archived: ["a", "b"],
    });
  });

  it("lo stesso gruppo scritto in modi diversi resta uno", () => {
    assert.deepEqual(shape([ws("b", " alfa "), ws("a", "Alfa")]).active, [["Alfa", "a", "b"]]);
  });

  it("l'ordine non dipende da quello di partenza, neanche a parità di nome", () => {
    const list = [
      ws("Sito", undefined, "2"),
      ws("sito", undefined, "1"),
      ws("App", "Sito", "3"),
      ws("App", "Città", "4"),
      ws("App", "Citta", "5"),
      ws("app", "SITO", "6"),
      archived("Sito", undefined, "8"),
      archived("sito", undefined, "7"),
    ];
    const expected = {
      active: [["Citta", "App#5"], ["Città", "App#4"], ["Sito", "App#3", "app#6"], "sito#1", "Sito#2"],
      archived: ["sito#7", "Sito#8"],
    };
    assert.deepEqual(shape(list), expected);
    assert.deepEqual(shape(list.toReversed()), expected);
  });

  it("elenco vuoto", () => {
    assert.deepEqual(settingsWorkspaces([]), { active: [], archived: [] });
  });

  it("l'elenco di partenza non cambia", () => {
    const list = Object.freeze([ws("b"), archived("z"), ws("a", "Gruppo"), archived("c")].map(Object.freeze));
    const before = structuredClone(list);
    settingsWorkspaces(list);
    assert.deepEqual(list, before);
  });
});

describe("ripristino di un archiviato", () => {
  it("torna nel suo gruppo, che ricompare se erano tutti archiviati", () => {
    const state = loaded(INITIAL_WORKSPACES, [archived("b", "Alfa"), archived("a", "Alfa"), ws("c")]);
    assert.deepEqual(groupsIn(settingsWorkspaces(state.list).active), []);

    const restored = updated(state, { ...state.list[0], archived: false });
    assert.deepEqual(shape(restored.list), { active: [["Alfa", "b"], "c"], archived: ["a"] });
  });
});
