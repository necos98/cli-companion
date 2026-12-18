import { describe, it } from "node:test";
import assert from "node:assert/strict";
import {
  DEFAULT_BOT_SETTINGS,
  INITIAL_CONFIG,
  createConfigStore,
  defaultIntegration,
  enabledEnvs,
  enabledIntegrations,
  patchConfig,
} from "../src/stores/config.ts";
import {
  INITIAL_UI,
  closeSettings,
  consumeIntent,
  createUiStore,
  modalOpen,
  openSettings,
  requestManager,
  setAddWorkspaceOpen,
  setDictationInstallOpen,
  setLocationWorkspace,
  setNewGroupWorkspace,
  setNotice,
  setOutdatedPlugins,
  setPaletteOpen,
  setSessionReady,
  setUpdateAvailable,
} from "../src/stores/ui.ts";

describe("config: patchConfig", () => {
  it("stato iniziale", () => {
    assert.equal(INITIAL_CONFIG.botSettings, DEFAULT_BOT_SETTINGS);
    assert.deepEqual(DEFAULT_BOT_SETTINGS, { names: [], agents: [] });
    assert.equal(INITIAL_CONFIG.profilesReady, false);
    assert.equal(INITIAL_CONFIG.showUsage, true);
  });

  it("stessi valori (Object.is) = stesso stato", () => {
    assert.equal(patchConfig(INITIAL_CONFIG, {}), INITIAL_CONFIG);
    assert.equal(patchConfig(INITIAL_CONFIG, { showUsage: true, globalLaunch: null }), INITIAL_CONFIG);
    assert.equal(patchConfig(INITIAL_CONFIG, { integrations: INITIAL_CONFIG.integrations }), INITIAL_CONFIG);
  });

  it("un array nuovo, anche se vuoto, è un cambiamento", () => {
    assert.notEqual(patchConfig(INITIAL_CONFIG, { integrations: [] }), INITIAL_CONFIG);
  });

  it("cambia solo i campi indicati e ignora gli undefined", () => {
    const next = patchConfig(INITIAL_CONFIG, { showUsage: false, appVersion: undefined });
    assert.equal(next.showUsage, false);
    assert.equal(next.appVersion, null);
    assert.equal(next.botSettings, INITIAL_CONFIG.botSettings);
  });

  it("lo store non notifica una patch a vuoto", () => {
    const store = createConfigStore();
    let calls = 0;
    store.subscribe(() => calls++);
    store.patch({ showUsage: true });
    assert.equal(calls, 0);
    store.patch({ globalLaunch: "builtin:claude" });
    assert.equal(calls, 1);
    assert.equal(store.getState().globalLaunch, "builtin:claude");
  });
});

describe("ui: dialoghi", () => {
  it("modalOpen vale per Impostazioni, dialogo di aggiunta, cambio di cartella e gruppo nuovo", () => {
    assert.ok(!modalOpen(INITIAL_UI));
    assert.ok(modalOpen(setNewGroupWorkspace(INITIAL_UI, "w1")));
    assert.ok(!modalOpen(setNewGroupWorkspace(setNewGroupWorkspace(INITIAL_UI, "w1"), null)));
    assert.ok(modalOpen(setAddWorkspaceOpen(INITIAL_UI, true)));
    assert.ok(modalOpen(setLocationWorkspace(INITIAL_UI, "w1")));
    assert.ok(modalOpen(setDictationInstallOpen(INITIAL_UI, true)));
    assert.equal(setDictationInstallOpen(INITIAL_UI, false), INITIAL_UI);
    assert.ok(!modalOpen(setLocationWorkspace(setLocationWorkspace(INITIAL_UI, "w1"), null)));
    assert.ok(modalOpen(openSettings(INITIAL_UI, "roles")));
    assert.ok(!modalOpen(closeSettings(openSettings(INITIAL_UI, "roles"))));
  });

  it("openSettings imposta pagina e workspace; aprire di nuovo uguale = stesso stato", () => {
    const s = openSettings(INITIAL_UI, "w-sessions", "w1");
    assert.deepEqual(s.settings, { open: true, tab: "w-sessions", workspaceId: "w1" });
    assert.equal(openSettings(s, "w-sessions", "w1"), s);
    assert.equal(openSettings(s, "w-sessions", undefined).settings.workspaceId, undefined);
  });

  it("closeSettings: chiuso = stesso stato; aperto = solo open falso", () => {
    assert.equal(closeSettings(INITIAL_UI), INITIAL_UI);
    const s = closeSettings(openSettings(INITIAL_UI, "updates"));
    assert.deepEqual(s.settings, { open: false, tab: "updates", workspaceId: undefined });
  });

  it("setAddWorkspaceOpen, setNotice, setUpdateAvailable, setSessionReady: stesso valore = stesso stato", () => {
    assert.equal(setAddWorkspaceOpen(INITIAL_UI, false), INITIAL_UI);
    assert.equal(setLocationWorkspace(INITIAL_UI, null), INITIAL_UI);
    const open = setLocationWorkspace(INITIAL_UI, "w1");
    assert.equal(open.locationWorkspaceId, "w1");
    assert.equal(setLocationWorkspace(open, "w1"), open);
    assert.equal(setNewGroupWorkspace(INITIAL_UI, null), INITIAL_UI);
    const grouping = setNewGroupWorkspace(INITIAL_UI, "w1");
    assert.equal(grouping.newGroupWorkspaceId, "w1");
    assert.equal(setNewGroupWorkspace(grouping, "w1"), grouping);
    assert.equal(setNotice(INITIAL_UI, null), INITIAL_UI);
    assert.equal(setUpdateAvailable(INITIAL_UI, false), INITIAL_UI);
    assert.equal(setSessionReady(INITIAL_UI, false), INITIAL_UI);
    assert.equal(setNotice(INITIAL_UI, "ciao").notice, "ciao");
    assert.equal(setSessionReady(INITIAL_UI, true).sessionReady, true);
  });

  it("setOutdatedPlugins: stessa lista = stesso stato", () => {
    const list = [];
    const s = setOutdatedPlugins(INITIAL_UI, list);
    assert.equal(s.outdatedPlugins, list);
    assert.equal(setOutdatedPlugins(s, list), s);
  });
});

describe("ui: richieste alla sezione Task", () => {
  it("una richiesta assegna un nonce crescente", () => {
    const first = requestManager(INITIAL_UI, { taskId: "t1" });
    assert.deepEqual(first.managerIntent, { taskId: "t1", nonce: 1 });
    const second = requestManager(first, { newTask: true });
    assert.deepEqual(second.managerIntent, { newTask: true, nonce: 2 });
    assert.equal(second.intentNonce, 2);
  });

  it("senza richiesta azzera quella pendente ma non consuma nonce; a vuoto = stesso stato", () => {
    const withIntent = requestManager(INITIAL_UI, { taskId: "t1" });
    const s = requestManager(withIntent);
    assert.equal(s.managerIntent, null);
    assert.equal(s.intentNonce, 1);
    assert.equal(requestManager(s), s);
  });

  it("consumeIntent azzera la richiesta una volta sola", () => {
    const s = requestManager(INITIAL_UI, { taskId: "t1" });
    const consumed = consumeIntent(s);
    assert.equal(consumed.managerIntent, null);
    assert.equal(consumeIntent(consumed), consumed);
  });
});

describe("ui: palette dei comandi", () => {
  it("si apre e si chiude; stesso valore = stesso stato", () => {
    assert.equal(setPaletteOpen(INITIAL_UI, false), INITIAL_UI);
    const open = setPaletteOpen(INITIAL_UI, true);
    assert.equal(open.paletteOpen, true);
    assert.equal(setPaletteOpen(open, true), open);
  });

  it("aperta conta come un dialogo: le scorciatoie globali tacciono", () => {
    assert.equal(modalOpen(INITIAL_UI), false);
    assert.equal(modalOpen(setPaletteOpen(INITIAL_UI, true)), true);
  });
});

describe("createUiStore", () => {
  it("le azioni a vuoto non notificano", () => {
    const store = createUiStore();
    let calls = 0;
    store.subscribe(() => calls++);
    store.closeSettings();
    store.requestManager();
    store.consumeIntent();
    store.setNotice(null);
    store.setPaletteOpen(false);
    assert.equal(calls, 0);
    store.requestManager({ taskId: "t" });
    store.consumeIntent();
    assert.equal(calls, 2);
  });
});

describe("config: selettori delle integrazioni", () => {
  const integration = (id, over = {}) => ({ id, name: id, enabled: true, is_default: false, envs: [], ...over });
  const state = (integrations) => ({ ...INITIAL_CONFIG, integrations });

  it("stato iniziale: nessuna integrazione, nessuna predefinita", () => {
    assert.deepEqual(INITIAL_CONFIG.integrations, []);
    assert.deepEqual(enabledIntegrations(INITIAL_CONFIG), []);
    assert.equal(defaultIntegration(INITIAL_CONFIG), null);
    assert.deepEqual(enabledEnvs(INITIAL_CONFIG), []);
  });

  it("i selettori considerano solo le abilitate", () => {
    const a = integration("a", { is_default: true });
    const b = integration("b", { enabled: false });
    const s = state([a, b]);
    assert.deepEqual(enabledIntegrations(s), [a]);
    assert.equal(defaultIntegration(s), a);
  });

  it("stesso riferimento finché l'elenco non cambia (niente ridisegni)", () => {
    const s = state([integration("a", { is_default: true })]);
    assert.equal(enabledIntegrations(s), enabledIntegrations({ ...s, showUsage: false }));
    assert.equal(enabledEnvs(s), enabledEnvs({ ...s, showUsage: false }));
  });

  it("un elenco nuovo è un cambiamento dello store", () => {
    const store = createConfigStore();
    let calls = 0;
    store.subscribe(() => calls++);
    store.patch({ integrations: [integration("a", { is_default: true })] });
    assert.equal(calls, 1);
    assert.equal(defaultIntegration(store.getState())?.id, "a");
  });
});
