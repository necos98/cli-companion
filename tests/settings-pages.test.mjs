import { describe, it } from "node:test";
import assert from "node:assert/strict";
import {
  APP_TABS,
  DEFAULT_SETTINGS_TAB,
  FIRST_WORKSPACE_TAB,
  WORKSPACE_TABS,
  isSettingsTab,
  normalizeTab,
  pageInfo,
  pageTitle,
  pagesOf,
  resolveWorkspaceId,
  scopeOf,
  tabForScope,
} from "../src/lib/settingsPages.ts";

describe("settingsPages: pagine e ambiti", () => {
  it("ogni pagina di un ambito è nell'elenco delle sue schede, nello stesso ordine", () => {
    assert.deepEqual(
      pagesOf("app").map((p) => p.id),
      [...APP_TABS],
    );
    assert.deepEqual(
      pagesOf("workspace").map((p) => p.id),
      [...WORKSPACE_TABS],
    );
  });

  it("le pagine sono quelle del piano: otto per l'app, cinque per il workspace", () => {
    assert.deepEqual(
      [...APP_TABS],
      ["general", "agents", "roles", "hours", "workspaces", "telegram", "transfer", "updates"],
    );
    assert.deepEqual([...WORKSPACE_TABS], ["w-general", "w-sessions", "w-automation", "w-delivery", "w-repository"]);
  });

  it("nessuna scheda sta in due ambiti e gli id sono unici", () => {
    const all = [...APP_TABS, ...WORKSPACE_TABS];
    assert.equal(new Set(all).size, all.length);
  });

  it("ogni pagina ha etichetta e descrizione", () => {
    for (const scope of ["app", "workspace"]) {
      for (const page of pagesOf(scope)) {
        assert.ok(page.label.trim().length > 0, page.id);
        assert.ok(page.description.trim().length > 0, page.id);
      }
    }
  });

  it("scopeOf: le pagine w-* sono del workspace, le altre dell'app", () => {
    for (const tab of APP_TABS) assert.equal(scopeOf(tab), "app", tab);
    for (const tab of WORKSPACE_TABS) assert.equal(scopeOf(tab), "workspace", tab);
  });

  it("isSettingsTab e normalizeTab: gli id vecchi non valgono e ripiegano sulla prima pagina", () => {
    for (const tab of [...APP_TABS, ...WORKSPACE_TABS]) {
      assert.ok(isSettingsTab(tab), tab);
      assert.equal(normalizeTab(tab), tab);
    }
    const old = ["general-launches", "bots", "schedule", "integrations", "launches", "worker", "repos", "archived"];
    for (const id of old) {
      assert.equal(isSettingsTab(id), false, id);
      assert.equal(normalizeTab(id), DEFAULT_SETTINGS_TAB, id);
    }
    assert.equal(isSettingsTab(undefined), false);
    assert.equal(isSettingsTab(3), false);
    assert.equal(normalizeTab(null), DEFAULT_SETTINGS_TAB);
  });

  it("tabForScope: nello stesso ambito resta dov'è, altrimenti va alla prima pagina dell'altro", () => {
    assert.equal(tabForScope("roles", "app"), "roles");
    assert.equal(tabForScope("w-delivery", "workspace"), "w-delivery");
    assert.equal(tabForScope("roles", "workspace"), FIRST_WORKSPACE_TAB);
    assert.equal(tabForScope("w-delivery", "app"), DEFAULT_SETTINGS_TAB);
    assert.equal(scopeOf(FIRST_WORKSPACE_TAB), "workspace");
    assert.equal(scopeOf(DEFAULT_SETTINGS_TAB), "app");
  });

  it("pageInfo trova la pagina di ogni scheda", () => {
    for (const tab of [...APP_TABS, ...WORKSPACE_TABS]) assert.equal(pageInfo(tab).id, tab);
  });

  it("pageTitle: nell'ambito Workspace segue il nome del workspace", () => {
    assert.deepEqual(pageTitle("roles", "lampo"), { title: "Ruoli", suffix: null });
    assert.deepEqual(pageTitle("w-sessions", "lampo"), { title: "Sessioni", suffix: "lampo" });
    assert.deepEqual(pageTitle("w-sessions"), { title: "Sessioni", suffix: null });
    assert.deepEqual(pageTitle("w-sessions", ""), { title: "Sessioni", suffix: null });
  });
});

describe("settingsPages: workspace da configurare", () => {
  it("quello richiesto, se esiste", () => {
    assert.equal(resolveWorkspaceId("b", ["a", "b", "c"]), "b");
  });
  it("altrimenti il primo", () => {
    assert.equal(resolveWorkspaceId("zz", ["a", "b"]), "a");
    assert.equal(resolveWorkspaceId(undefined, ["a", "b"]), "a");
  });
  it("nessun workspace: null", () => {
    assert.equal(resolveWorkspaceId("a", []), null);
    assert.equal(resolveWorkspaceId(undefined, []), null);
  });
});
