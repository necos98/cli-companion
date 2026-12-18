import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { EMPTY_LAYOUT, openTab } from "../src/lib/layout.ts";
import { createSessionsPublisher, openSessions } from "../src/stores/openSessions.ts";

const PROFILES = [
  { agent_id: "alfa", session_resume: { command_names: ["alfa"] }, capabilities: ["chat-bridge"] },
  { agent_id: "muto", session_resume: { command_names: ["muto"] }, capabilities: [] },
];
const WORKSPACES = [
  { id: "w1", name: "Uno", launches: [{ id: "dev", name: "Sviluppo", command: "alfa" }] },
  { id: "w2", name: "Due", launches: [] },
];
const tab = (key, extra = {}) => ({
  key,
  workspaceId: "w1",
  command: "alfa",
  startCommand: "alfa",
  bot: "Bolt",
  ...extra,
});
const user = (text) => ({ kind: "user", id: "u", text, origin: "chat", truncated: false });

function sessions(tabs, { runtime = {}, chats = {}, workspaces = WORKSPACES } = {}) {
  return openSessions({
    layout: tabs.reduce((l, t) => openTab(l, t.workspaceId, t.key), EMPTY_LAYOUT),
    tabs,
    runtime,
    workspaces,
    builtins: [],
    profiles: PROFILES,
    chatItems: (tabId) => chats[tabId] ?? [],
  });
}

describe("openSessions", () => {
  it("elenca solo le sessioni con un agente vivo che ha la chat", () => {
    const tabs = [
      tab("ok"),
      tab("shell", { startCommand: "" }),
      tab("senza-chat", { startCommand: "muto" }),
      tab("mai-avviata", { pendingLaunch: true }),
      tab("in-avvio", { starting: true }),
      tab("uscito"),
      tab("altro", { workspaceId: "w2" }),
    ];
    const runtime = { uscito: { busy: false, agent: { agentId: "alfa", phase: "idle", ended: true } } };
    assert.deepEqual(
      sessions(tabs, { runtime }).map((s) => s.tab_id),
      ["ok", "altro"],
    );
    const onlyFirst = WORKSPACES.slice(0, 1);
    assert.deepEqual(
      sessions(tabs, { runtime, workspaces: onlyFirst }).map((s) => s.tab_id),
      ["ok"],
      "un workspace archiviato non si mostra",
    );
  });

  it("una sessione ferma prima di cominciare aspetta una risposta nel terminale", () => {
    const runtime = {
      ferma: { busy: false, startup: { kind: "waiting", dialog: null } },
      finita: { busy: false, startup: { kind: "ended", reason: "x" } },
    };
    assert.deepEqual(
      sessions([tab("ferma"), tab("finita")], { runtime }).map((s) => [s.tab_id, s.awaits_terminal, s.activity]),
      [
        ["ferma", true, "wait"],
        ["finita", false, "idle"],
      ],
    );
  });

  it("il titolo è quello dell'intestazione: task, primo messaggio, avvio", () => {
    const tabs = [tab("a", { launchId: "dev" }), tab("b"), tab("c", { automated: true })];
    const found = sessions(tabs, {
      chats: { b: [user("Sistema il menu\ndel sito")], c: [user("prompt")] },
      runtime: { c: { busy: false, automation: { title: "Titolo del task", status: "running", agentId: "alfa" } } },
    });
    assert.deepEqual(
      found.map((s) => [s.title, s.worker, s.activity]),
      [
        ["Sviluppo", false, "idle"],
        ["Sistema il menu", false, "idle"],
        ["Titolo del task", true, "run"],
      ],
    );
  });

  it("dice se l'agente aspetta una risposta nel terminale", () => {
    const waiting = (waitKind) =>
      sessions([tab("a")], {
        runtime: { a: { busy: false, agent: { agentId: "alfa", phase: "needs-input", waitKind, ended: false } } },
      })[0];
    assert.equal(waiting("permission").awaits_terminal, true);
    assert.equal(waiting("permission").activity, "wait");
    assert.equal(waiting("idle").awaits_terminal, false);
  });
});

describe("createSessionsPublisher", () => {
  const entry = (title) => ({
    tab_id: "a",
    agent_id: "alfa",
    title,
    activity: "idle",
    awaits_terminal: false,
    worker: false,
  });

  function bench() {
    const b = { current: [entry("uno")], sent: [], errors: [], pending: null, fail: false };
    b.publisher = createSessionsPublisher({
      read: () => b.current,
      publish: (list) => {
        b.sent.push(list[0].title);
        return b.fail ? Promise.reject(new Error("no")) : Promise.resolve();
      },
      onError: (err) => b.errors.push(err.message),
      later: (run) => {
        assert.equal(b.pending, null, "una pubblicazione in attesa alla volta");
        b.pending = run;
        return () => (b.pending = null);
      },
    });
    b.tick = () => {
      const run = b.pending;
      b.pending = null;
      run?.();
      return new Promise((resolve) => setImmediate(resolve));
    };
    return b;
  }

  it("raccoglie i cambiamenti e tace se non cambia nulla", async () => {
    const b = bench();
    b.publisher.changed();
    b.publisher.changed();
    await b.tick();
    b.publisher.changed();
    await b.tick();
    assert.deepEqual(b.sent, ["uno"]);
    b.current = [entry("due")];
    b.publisher.changed();
    await b.tick();
    assert.deepEqual(b.sent, ["uno", "due"]);
  });

  it("dopo un errore riprova al prossimo cambiamento", async () => {
    const b = bench();
    b.fail = true;
    b.publisher.changed();
    await b.tick();
    assert.deepEqual(b.errors, ["no"]);
    b.fail = false;
    b.publisher.changed();
    await b.tick();
    assert.deepEqual(b.sent, ["uno", "uno"]);
  });

  it("fermato, non pubblica più ciò che aspettava", async () => {
    const b = bench();
    b.publisher.changed();
    b.publisher.stop();
    await b.tick();
    assert.deepEqual(b.sent, []);
  });
});
