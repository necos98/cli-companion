import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { EMPTY_LAYOUT, computePaneLayouts, openTab, reorderTabs, toggleMaximize } from "../src/lib/layout.ts";
import {
  INITIAL_DASHBOARD,
  activate,
  chooseView,
  createDashboardStore,
  dashboardPaneView,
  dashboardTerminals,
  dashboardView,
  forget,
  resize,
  step,
  toggleMaximized,
} from "../src/stores/dashboard.ts";
import { INITIAL_PANE_VIEWS, paneViewOf } from "../src/stores/paneView.ts";
import { samePaneLayout } from "../src/stores/layout.ts";
import { visibleWorkspaces } from "../src/stores/workspaces.ts";

const ws = (id, extra = {}) => ({ id, name: `WS ${id}`, launches: [], ...extra });
const tab = (key, workspaceId, extra = {}) => ({
  key,
  workspaceId,
  command: "",
  startCommand: "",
  bot: "Bolt",
  ...extra,
});

/** w1: a, auto (worker), b — w2: c — w3: d. Aperti in un ordine diverso da quello della sidebar. */
const TABS = [tab("d", "w3"), tab("a", "w1"), tab("auto", "w1", { automated: true }), tab("c", "w2"), tab("b", "w1")];
const WORKSPACES = [ws("w1"), ws("w2"), ws("w3")];
const layoutOf = (tabs) => tabs.reduce((l, t) => openTab(l, t.workspaceId, t.key), EMPTY_LAYOUT);
const keys = (tabs = TABS, workspaces = WORKSPACES, layout = layoutOf(tabs)) =>
  dashboardTerminals(layout, tabs, workspaces).map((t) => t.key);

const LARGE = { width: 2290, height: 1290 };
const terminals = (n) => Array.from({ length: n }, (_, i) => ({ key: `t${i}`, workspaceId: `w${i % 3}` }));

describe("dashboard: quali terminali e in che ordine", () => {
  it("workspace nell'ordine della sidebar, poi le sessioni dell'utente e i worker", () => {
    assert.deepEqual(keys(), ["a", "b", "auto", "c", "d"]);
    assert.deepEqual(keys(TABS, [ws("w3"), ws("w1"), ws("w2")]), ["d", "a", "b", "auto", "c"]);
  });

  it("i workspace di un gruppo stanno insieme, come nella sidebar", () => {
    const grouped = [ws("w1", { group: "Alfa" }), ws("w2"), ws("w3", { group: "alfa" })];
    assert.deepEqual(keys(TABS, grouped), ["a", "b", "auto", "d", "c"]);
  });

  it("dentro un workspace segue l'ordine dei pannelli", () => {
    assert.deepEqual(keys(TABS, WORKSPACES, reorderTabs(layoutOf(TABS), "b", "a")), ["b", "a", "auto", "c", "d"]);
  });

  it("escluse le bozze di chat mai partite, anche mentre partono", () => {
    const drafts = [
      ...TABS,
      tab("bozza", "w2", { pendingLaunch: true }),
      tab("parte", "w2", { pendingLaunch: true, starting: true }),
    ];
    assert.deepEqual(keys(drafts), keys());
    const started = [...TABS, tab("bozza", "w2", { pendingLaunch: false })];
    assert.deepEqual(keys(started), ["a", "b", "auto", "c", "bozza", "d"]);
  });

  it("esclusi i workspace archiviati", () => {
    const list = [ws("w1"), ws("w2", { archived: true }), ws("w3")];
    assert.deepEqual(keys(TABS, visibleWorkspaces({ list, status: "ready", error: null })), ["a", "b", "auto", "d"]);
  });

  it("un terminale che si apre o si chiude non riordina gli altri", () => {
    const opened = [...TABS, tab("nuovo", "w1")];
    assert.deepEqual(
      keys(opened).filter((k) => k !== "nuovo"),
      keys(),
    );
  });
});

describe("dashboard: pannello attivo e ingrandito", () => {
  it("all'inizio nessuno ha la tastiera; un clic la dà a uno solo", () => {
    const list = terminals(3);
    assert.ok(Object.values(dashboardView(list, INITIAL_DASHBOARD).panes).every((p) => p.visible && !p.focused));
    const { panes } = dashboardView(list, activate(activate(INITIAL_DASHBOARD, "t0"), "t2"));
    assert.deepEqual(
      Object.keys(panes).filter((k) => panes[k].focused),
      ["t2"],
    );
  });

  it("un terminale nuovo non prende la tastiera e non toglie l'ingrandito", () => {
    const s = toggleMaximized(INITIAL_DASHBOARD, "t1");
    const { panes } = dashboardView(terminals(5), s);
    assert.deepEqual(
      Object.keys(panes).filter((k) => panes[k].visible),
      ["t1"],
    );
    assert.deepEqual(panes.t1.rect, { left: 0, top: 0, width: 100, height: 100 });
    assert.ok(panes.t1.focused && panes.t1.maximized);
    assert.equal(panes.t4.rect, null);
  });

  it("chiuso il terminale attivo la tastiera non passa a nessun altro", () => {
    const s = forget(toggleMaximized(INITIAL_DASHBOARD, "t1"), "t1");
    assert.deepEqual([s.activeKey, s.maximizedKey], [null, null]);
    assert.ok(Object.values(dashboardView(terminals(1), s).panes).every((p) => p.visible && !p.focused));
  });

  it("chiuso un altro terminale l'attivo resta", () => {
    const s = activate(INITIAL_DASHBOARD, "t1");
    assert.equal(forget(s, "t0"), s);
  });

  it("un attivo o un ingrandito che non c'è più non conta (workspace archiviato)", () => {
    const view = dashboardView(terminals(2), toggleMaximized(INITIAL_DASHBOARD, "sparito"));
    assert.deepEqual([view.activeKey, view.maximizedKey], [null, null]);
    assert.ok(Object.values(view.panes).every((p) => p.visible));
  });

  it("il secondo comando torna alla griglia e lascia la tastiera lì", () => {
    const s = toggleMaximized(toggleMaximized(INITIAL_DASHBOARD, "t1"), "t1");
    assert.deepEqual([s.activeKey, s.maximizedKey], ["t1", null]);
  });

  it("terminale dopo e prima, girando; senza attivo si parte dal bordo", () => {
    const order = ["a", "b", "c"];
    const next = (s) => step(s, order, 1);
    const prev = (s) => step(s, order, -1);
    assert.equal(next(INITIAL_DASHBOARD).activeKey, "a");
    assert.equal(prev(INITIAL_DASHBOARD).activeKey, "c");
    assert.equal(next(activate(INITIAL_DASHBOARD, "c")).activeKey, "a");
    assert.equal(prev(activate(INITIAL_DASHBOARD, "a")).activeKey, "c");
    assert.equal(step(INITIAL_DASHBOARD, [], 1), INITIAL_DASHBOARD);
    const big = next(toggleMaximized(INITIAL_DASHBOARD, "a"));
    assert.deepEqual([big.activeKey, big.maximizedKey], ["b", "b"], "con uno ingrandito si ingrandisce il nuovo");
  });

  it("un riquadro non cambia quando cambia l'attivo fra altri due", () => {
    const list = terminals(4);
    const before = dashboardView(list, activate(INITIAL_DASHBOARD, "t0")).panes;
    const after = dashboardView(list, activate(INITIAL_DASHBOARD, "t1")).panes;
    assert.ok(samePaneLayout(before.t3, after.t3));
    assert.ok(!samePaneLayout(before.t1, after.t1));
  });

  it("con molti terminali il contenuto è più alto dell'area; ingrandito la riempie", () => {
    const s = resize(INITIAL_DASHBOARD, LARGE);
    assert.ok(dashboardView(terminals(20), s).height > LARGE.height);
    assert.equal(dashboardView(terminals(20), toggleMaximized(s, "t3")).height, null);
  });
});

describe("dashboard: separata dai workspace", () => {
  it("attivare, ingrandire e passare avanti non toccano la disposizione dei workspace", () => {
    const layout = toggleMaximize(layoutOf(TABS), "a");
    const before = structuredClone(computePaneLayouts(layout));
    const list = dashboardTerminals(layout, TABS, WORKSPACES);
    let s = activate(INITIAL_DASHBOARD, "d");
    s = toggleMaximized(s, "c");
    s = step(
      s,
      list.map((t) => t.key),
      1,
    );
    assert.equal(dashboardView(list, s).maximizedKey, "d");
    assert.deepEqual(computePaneLayouts(layout), before);
    assert.equal(layout.groups.find((g) => g.workspaceId === "w1").maximizedTabId, "a");
  });

  it("un pannello nascosto nel suo workspace da un ingrandito qui si vede", () => {
    const layout = toggleMaximize(layoutOf(TABS), "a");
    const { panes } = dashboardView(dashboardTerminals(layout, TABS, WORKSPACES), INITIAL_DASHBOARD);
    assert.ok(panes.b.visible && panes.b.rect !== null);
  });

  it("qui si vede il terminale; la chat si sceglie tab per tab e non cambia la scelta del workspace", () => {
    assert.equal(dashboardPaneView(INITIAL_DASHBOARD, "a"), "terminal");
    const s = chooseView(INITIAL_DASHBOARD, "a", "chat");
    assert.deepEqual([dashboardPaneView(s, "a"), dashboardPaneView(s, "b")], ["chat", "terminal"]);
    assert.equal(paneViewOf(INITIAL_PANE_VIEWS, "b"), "chat", "nel workspace resta la chat");
    assert.equal(dashboardPaneView(chooseView(s, "a", "terminal"), "a"), "terminal");
    assert.equal(dashboardPaneView(forget(s, "a"), "a"), "terminal", "tab chiuso: scelta dimenticata");
  });
});

describe("dashboard: archivio", () => {
  it("notifica solo se cambia qualcosa", () => {
    const store = createDashboardStore();
    let calls = 0;
    store.subscribe(() => calls++);
    store.activate("a");
    store.activate("a");
    store.chooseView("a", "terminal");
    store.forget("b");
    assert.equal(calls, 1);
    store.resize({ ...LARGE });
    store.resize({ ...LARGE });
    assert.equal(calls, 2);
  });
});
