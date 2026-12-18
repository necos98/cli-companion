import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import {
  ACTIVITY_LEGEND,
  activitySignals,
  activityState,
  JUST_FINISHED_MS,
  NO_ACTIVITY,
  RECENTLY_FINISHED_MS,
  sameSignals,
  workspaceActivity,
} from "../src/lib/workspaceActivity.ts";

const NOW = 1_800_000_000_000;
const MINUTE = 60_000;
const HOUR = 60 * MINUTE;

const signal = (working, age) => ({ working, finishedAt: age === null ? null : NOW - age });
const state = (working, age) => activityState(signal(working, age), NOW);

const task = (status, finished_at = null, updated_at = NOW) => ({ status, finished_at, updated_at });
const signals = (over = {}) =>
  activitySignals({ workspaces: [{ id: "a" }, { id: "b" }], boards: {}, sessions: [], turnEnds: {}, ...over });
const ofTasks = (...tasks) => signals({ boards: { a: { tasks } } }).a;

describe("attività: la regola e il suo ordine", () => {
  it("le soglie sono 5 minuti e 24 ore", () => {
    assert.equal(JUST_FINISHED_MS, 5 * MINUTE);
    assert.equal(RECENTLY_FINISHED_MS, 24 * HOUR);
  });

  it("appena finito vince anche se intanto si lavora ad altro", () => {
    assert.equal(state(true, 2 * MINUTE), "just-finished");
    assert.equal(state(false, 2 * MINUTE), "just-finished");
  });

  it("al lavoro vince su finito da poco, e vale senza nulla di finito", () => {
    assert.equal(state(true, 3 * HOUR), "working");
    assert.equal(state(true, null), "working");
  });

  it("fermo: finito da poco, oppure nessuno stato", () => {
    assert.equal(state(false, 3 * HOUR), "recently-finished");
    assert.equal(state(false, 30 * HOUR), null);
    assert.equal(activityState(NO_ACTIVITY, NOW), null);
  });

  it("confine dei 5 minuti: allo scadere non è più appena finito", () => {
    assert.equal(state(false, 5 * MINUTE - 1), "just-finished");
    assert.equal(state(false, 5 * MINUTE), "recently-finished");
    assert.equal(state(true, 5 * MINUTE), "working");
  });

  it("confine delle 24 ore: allo scadere il pallino sparisce", () => {
    assert.equal(state(false, 24 * HOUR - 1), "recently-finished");
    assert.equal(state(false, 24 * HOUR), null);
    assert.equal(state(true, 24 * HOUR), "working");
  });

  it("lo stesso segnale cambia stato solo con l'ora", () => {
    const s = { working: false, finishedAt: NOW };
    assert.deepEqual(
      [NOW, NOW + 5 * MINUTE, NOW + 24 * HOUR].map((now) => activityState(s, now)),
      ["just-finished", "recently-finished", null],
    );
  });

  it("una fine più recente dell'orologio dell'interfaccia è appena avvenuta", () => {
    assert.equal(state(false, -20_000), "just-finished");
  });
});

describe("attività: le parole", () => {
  const label = (working, age) => workspaceActivity(signal(working, age), NOW)?.label;

  it("dice cosa succede e da quanto", () => {
    assert.equal(label(true, null), "Al lavoro");
    assert.equal(label(false, 2 * MINUTE), "Finito 2 min fa");
    assert.equal(label(true, 2 * MINUTE), "Finito 2 min fa");
    assert.equal(label(false, 3 * HOUR), "Finito 3 h fa");
    assert.equal(label(false, -20_000), "Finito adesso");
  });

  it("senza stato non c'è nulla da mostrare", () => {
    assert.equal(workspaceActivity(NO_ACTIVITY, NOW), null);
  });

  it("la legenda ha una voce per stato, nell'ordine della regola, con le soglie vere", () => {
    assert.deepEqual(
      ACTIVITY_LEGEND.map((l) => l.state),
      ["just-finished", "working", "recently-finished"],
    );
    assert.match(ACTIVITY_LEGEND[0].hint, /ultimi 5 minuti/);
    assert.match(ACTIVITY_LEGEND[2].hint, /ultime 24 ore/);
  });
});

describe("attività: i segnali dagli archivi", () => {
  it("lavora con un task in corso, non con quelli in attesa", () => {
    assert.deepEqual(ofTasks(task("running")), { working: true, finishedAt: null });
    assert.deepEqual(ofTasks(task("queued"), task("standby")), NO_ACTIVITY);
  });

  it("lavora con una sessione al lavoro o che aspetta l'utente, solo nel suo workspace", () => {
    for (const tone of ["run", "wait"]) {
      const s = signals({ sessions: [{ workspaceId: "a", tone }] });
      assert.equal(s.a.working, true, tone);
      assert.equal(s.b.working, false, tone);
    }
    for (const tone of ["idle", "ok", "err"]) {
      assert.equal(signals({ sessions: [{ workspaceId: "a", tone }] }).a.working, false, tone);
    }
  });

  it("conta la fine più recente fra i task fatti", () => {
    assert.equal(
      ofTasks(task("done", NOW - HOUR), task("done", NOW - MINUTE), task("done", NOW - 2 * HOUR)).finishedAt,
      NOW - MINUTE,
    );
  });

  it("un task fatto senza istante di fine vale per l'ultimo aggiornamento", () => {
    assert.equal(ofTasks(task("done", null, NOW - HOUR)).finishedAt, NOW - HOUR);
  });

  it("i task falliti non contano, anche se più recenti", () => {
    assert.deepEqual(ofTasks(task("failed", NOW)), NO_ACTIVITY);
    assert.equal(ofTasks(task("done", NOW - HOUR), task("failed", NOW)).finishedAt, NOW - HOUR);
  });

  it("fra task e turni manuali vince la fine più recente", () => {
    const boards = { a: { tasks: [task("done", NOW - HOUR)] } };
    assert.equal(signals({ boards, turnEnds: { a: NOW - MINUTE } }).a.finishedAt, NOW - MINUTE);
    assert.equal(signals({ boards, turnEnds: { a: NOW - 2 * HOUR } }).a.finishedAt, NOW - HOUR);
  });

  it("workspace senza board: contano solo le sessioni", () => {
    assert.deepEqual(signals(), { a: NO_ACTIVITY, b: NO_ACTIVITY });
    assert.deepEqual(signals({ turnEnds: { a: NOW } }).a, { working: false, finishedAt: NOW });
  });

  it("sameSignals confronta per valore", () => {
    assert.ok(sameSignals(signals(), signals()));
    assert.ok(!sameSignals(signals(), signals({ turnEnds: { a: NOW } })));
    assert.ok(!sameSignals(signals(), signals({ workspaces: [{ id: "a" }] })));
    assert.ok(!sameSignals(signals({ workspaces: [{ id: "a" }] }), signals({ workspaces: [{ id: "c" }] })));
  });
});

describe("attività: gli stili del pallino", () => {
  const css = readFileSync(new URL("../src/index.css", import.meta.url), "utf8");
  const rule = (name) => css.match(new RegExp(`\\n\\.activity-dot\\[data-state="${name}"\\] \\{([^}]*)\\}`))?.[1] ?? "";
  const color = (name) => css.match(new RegExp(`--${name}: (#[0-9a-f]{6});`))?.[1];

  it("pulsa solo quando ha appena finito", () => {
    assert.match(rule("just-finished"), /animation:/);
    assert.match(rule("working"), /background:/);
    assert.doesNotMatch(rule("working"), /animation:/);
    assert.match(rule("recently-finished"), /--activity-recent/);
    assert.doesNotMatch(rule("recently-finished"), /animation:|box-shadow:/);
  });

  it("senza animazioni appena finito resta diverso da al lavoro", () => {
    const reduced = css.slice(css.indexOf("@media (prefers-reduced-motion: reduce)"));
    assert.match(reduced, /\.activity-dot\[data-state="just-finished"\] \{\s*animation: none;/);
    assert.match(rule("just-finished"), /outline:/);
    assert.doesNotMatch(rule("working"), /outline:/);
  });

  it("il giallo non è l'ambra di aspetta te", () => {
    assert.ok(color("activity-recent"));
    assert.notEqual(color("activity-recent"), color("status-attention"));
  });
});
