import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import {
  chosenForGroup,
  cleanGroupName,
  existingGroupName,
  groupKey,
  groupKeyOf,
  groupKeys,
  groupsIn,
  listedIn,
  MAX_GROUP_NAME_LENGTH,
  ungroupedIn,
  workspaceBlocks,
} from "../src/lib/workspaceGroups.ts";
import { visibleWorkspaces } from "../src/stores/workspaces.ts";

const ws = (id, group) => ({ id, name: id, ...(group === undefined ? {} : { group }) });
const ids = (list) => list.map((w) => w.id);

/** Forma compatta: "a" per un workspace, ["Nome", membri, elencati] per un gruppo. */
const shape = (blocks) =>
  blocks.map((b) => (b.kind === "group" ? [b.name, ids(b.members).join(""), ids(b.shown).join("")] : b.ws.id));

describe("nome di un gruppo", () => {
  it("si ripulisce dagli spazi e si confronta senza maiuscole", () => {
    assert.equal(cleanGroupName("  Clienti \t Nord "), "Clienti Nord");
    assert.equal(groupKey(" CLIENTI  nord"), groupKey("Clienti Nord"));
    assert.notEqual(groupKey("Clienti Nord"), groupKey("ClientiNord"));
  });

  it("assente o di soli spazi: nessun gruppo", () => {
    for (const w of [ws("a"), ws("a", ""), ws("a", "  ")]) assert.equal(groupKeyOf(w), null);
  });

  it("il limite è quello del backend", () => {
    const rust = readFileSync(new URL("../src-tauri/src/workspaces/validate.rs", import.meta.url), "utf8");
    assert.equal(Number(rust.match(/MAX_GROUP_NAME_LEN: usize = (\d+)/)[1]), MAX_GROUP_NAME_LENGTH);
  });
});

describe("elenco raccolto in gruppi", () => {
  const LIST = [ws("a"), ws("b", "Alfa"), ws("c"), ws("d", " alfa "), ws("e", "Beta")];

  it("ogni gruppo sta dove sta il suo primo membro, di cui prende il nome", () => {
    assert.deepEqual(shape(workspaceBlocks(LIST)), ["a", ["Alfa", "bd", "bd"], "c", ["Beta", "e", "e"]]);
  });

  it("senza gruppi l'elenco resta com'è", () => {
    assert.deepEqual(shape(workspaceBlocks([ws("a"), ws("b")])), ["a", "b"]);
    assert.deepEqual(workspaceBlocks([]), []);
  });

  it("con ricerca o filtri i nascosti restano membri ma non si elencano; un gruppo senza risultati sparisce", () => {
    const shown = [LIST[2], LIST[3]];
    assert.deepEqual(shape(workspaceBlocks(LIST, shown)), [["Alfa", "bd", "d"], "c"]);
    assert.deepEqual(workspaceBlocks(LIST, []), []);
  });

  it("un archiviato conserva il gruppo ma non lo tiene visibile", () => {
    const list = [
      { ...ws("a", "Alfa"), archived: true },
      ws("b"),
      ws("c", "Beta"),
      { ...ws("d", "Beta"), archived: true },
    ];
    const visible = visibleWorkspaces({ list, status: "ready", error: null });
    assert.deepEqual(shape(workspaceBlocks(visible)), ["b", ["Beta", "c", "c"]]);
    assert.deepEqual([...groupKeys(visible)], ["beta"]);
    assert.equal(existingGroupName(list, "alfa"), "Alfa", "il suo nome resta comunque preso");
  });

  it("separa gruppi e workspace sciolti, ed elenca nell'ordine in cui si vedono", () => {
    const blocks = workspaceBlocks(LIST, [LIST[0], LIST[2], LIST[3], LIST[4]]);
    assert.deepEqual(
      groupsIn(blocks).map((g) => g.key),
      ["alfa", "beta"],
    );
    assert.deepEqual(ids(ungroupedIn(blocks)), ["a", "c"]);
    assert.deepEqual(ids(listedIn(blocks)), ["a", "d", "c", "e"]);
  });
});

describe("gruppo esistente con il nome scritto", () => {
  it("lo trova comunque sia scritto, e risponde con il nome che ha", () => {
    const list = [ws("a"), ws("b", "Alfa Uno")];
    assert.equal(existingGroupName(list, " ALFA  uno "), "Alfa Uno");
    assert.equal(existingGroupName(list, "Alfa"), null);
    assert.equal(existingGroupName(list, "  "), null, "i workspace senza gruppo non sono un gruppo");
  });
});

describe("workspace preselezionati per un gruppo nuovo", () => {
  const named = (name) => ({ id: name, name });
  const LIST = [named("atlas-api"), named("Atlas-Web"), named("vecchio-atlas"), named("Città"), named("altro")];
  const chosen = (name, choices = {}) => ids(chosenForGroup(LIST, name, choices));

  it("sono quelli il cui nome inizia con il testo, senza badare a maiuscole, accenti e spazi ai bordi", () => {
    assert.deepEqual(chosen("Atlas"), ["atlas-api", "Atlas-Web"]);
    assert.deepEqual(chosen("  ATLAS-w "), ["Atlas-Web"]);
    assert.deepEqual(chosen("citta"), ["Città"]);
  });

  it("senza testo non si preseleziona nulla", () => {
    assert.deepEqual(chosen(""), []);
    assert.deepEqual(chosen("   "), []);
  });

  it("una scelta manuale vale qualunque cosa si scriva dopo", () => {
    const choices = { "atlas-api": false, altro: true };
    assert.deepEqual(chosen("", choices), ["altro"]);
    assert.deepEqual(chosen("Atlas", choices), ["Atlas-Web", "altro"]);
    assert.deepEqual(chosen("vecchio", choices), ["vecchio-atlas", "altro"]);
  });
});
