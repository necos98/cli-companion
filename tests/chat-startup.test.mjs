// L'avvio di una sessione con la chat: cosa si osserva e quando, il messaggio che aspetta, la
// risposta a un dialogo un tasto alla volta.
import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { FAST_MS, answerStartupDialog, createStartupMonitor } from "../src/lib/chatStartup.ts";
import { createChatSendsStore } from "../src/stores/chatSends.ts";

const flush = () => new Promise((resolve) => setImmediate(resolve));
const STARTING = { kind: "starting" };
const READY = { kind: "ready" };
const STUCK = { kind: "waiting", dialog: null };
const ENDED = { kind: "ended", reason: "cartella non confermata" };

/** Un monitor con il tempo in mano al test: `tick()` fa la prossima osservazione. */
function bench({ chatOpen = true } = {}) {
  const b = { answer: STARTING, screen: ["riga"], chatOpen, published: [], errors: [], probes: [], timer: null };
  b.monitor = createStartupMonitor({
    screen: () => b.screen,
    probe: async (tabId, agentId, screen) => {
      b.probes.push([tabId, agentId, screen]);
      if (b.answer instanceof Error) throw b.answer;
      return b.answer;
    },
    chatOpen: () => b.chatOpen,
    publish: (_tabId, notice) => b.published.push(notice),
    onError: (err) => b.errors.push(err),
    later: (run, ms) => {
      const timer = { run, ms };
      b.timer = timer;
      return () => {
        if (b.timer === timer) b.timer = null;
      };
    },
  });
  b.tick = async (answer) => {
    if (answer) b.answer = answer;
    const { run } = b.timer;
    b.timer = null;
    run();
    await flush();
  };
  b.monitor.watch("t", "alfa");
  return b;
}

const signal = () => new AbortController().signal;

describe("osservazione dell'avvio", () => {
  it("un avvio lento ma regolare non mostra nulla e finisce da solo", async () => {
    const b = bench();
    b.monitor.watch("t", "alfa");
    for (let i = 0; i < 5; i += 1) await b.tick(STARTING);
    await b.tick(READY);
    assert.deepEqual(b.published, []);
    assert.deepEqual(b.probes[0], ["t", "alfa", ["riga"]]);
    assert.equal(b.timer, null, "una sessione pronta non si osserva piu'");
    assert.equal(b.monitor.isStarting("t"), false);
  });

  it("un'attesa si pubblica una volta e sparisce quando la sessione e' pronta", async () => {
    const b = bench();
    await b.tick(STUCK);
    await b.tick({ ...STUCK });
    await b.tick(READY);
    assert.deepEqual(b.published, [STUCK, undefined]);
  });

  it("rallenta quando l'avvio non e' piu' recente, non mentre si aspetta l'utente", async () => {
    const b = bench();
    assert.equal(b.timer.ms, FAST_MS);
    for (let i = 0; i < 80; i += 1) await b.tick(STARTING);
    assert.ok(b.timer.ms > FAST_MS);
    await b.tick(STUCK);
    assert.equal(b.timer.ms, FAST_MS);
  });

  it("un hook dell'agente azzera l'attesa; senza la chat aperta non c'e' altro da osservare", async () => {
    const b = bench({ chatOpen: false });
    await b.tick(STUCK);
    b.monitor.agentSpoke("t");
    assert.deepEqual(b.published, [STUCK, undefined]);
    await b.tick();
    assert.equal(b.probes.length, 1);
    assert.equal(b.monitor.isStarting("t"), false);
  });

  it("un errore si segnala una volta e si riprova; senza terminale si aspetta", async () => {
    const b = bench();
    await b.tick(new Error("giu'"));
    await b.tick();
    assert.equal(b.errors.length, 1);
    b.screen = null;
    await b.tick(READY);
    assert.equal(b.monitor.isStarting("t"), true);
    b.screen = [];
    await b.tick();
    assert.equal(b.monitor.isStarting("t"), false);
  });

  it("chiuso il tab non si osserva piu', nemmeno se una risposta arriva dopo", async () => {
    const b = bench();
    b.answer = STUCK;
    b.timer.run();
    b.timer = null;
    b.monitor.forget("t");
    await flush();
    assert.deepEqual([b.published, b.timer], [[], null]);
  });
});

describe("il messaggio che aspetta la sessione", () => {
  it("parte una volta sola, quando la sessione e' pronta", async () => {
    const b = bench();
    let sent = 0;
    void b.monitor.ready("t", signal()).then(() => (sent += 1));
    await b.tick(STUCK);
    assert.equal(sent, 0);
    await b.tick(READY);
    assert.equal(sent, 1);
    b.monitor.agentSpoke("t");
    b.monitor.forget("t");
    await flush();
    assert.equal(sent, 1);
  });

  it("annullato non parte piu'", async () => {
    const b = bench();
    const abort = new AbortController();
    const waiting = b.monitor.ready("t", abort.signal);
    await b.tick(STUCK);
    abort.abort();
    await assert.rejects(waiting, { why: "cancelled" });
    await b.tick(READY);
    await assert.rejects(b.monitor.ready("t", abort.signal), { why: "cancelled" });
  });

  it("l'agente uscito o il tab chiuso lo fermano, e un avvio nuovo lo lascia ripartire", async () => {
    const b = bench();
    const first = assert.rejects(b.monitor.ready("t", signal()), { why: "ended", message: ENDED.reason });
    await b.tick(ENDED);
    await first;
    await assert.rejects(b.monitor.ready("t", signal()), { why: "ended" });
    assert.deepEqual(b.published, [ENDED]);
    await b.tick(STARTING);
    const closed = assert.rejects(b.monitor.ready("t", signal()), { why: "closed" });
    b.monitor.forget("t");
    await closed;
  });

  it("senza un avvio in corso non aspetta", () => bench().monitor.ready("altro", signal()));
});

describe("invii della chat", () => {
  it("uno per tab, annullabile solo finche' e' trattenuto", () => {
    const sends = createChatSendsStore();
    const first = sends.begin("t");
    assert.equal(sends.begin("t"), null, "un secondo invio non comincia");
    assert.ok(sends.begin("u"));
    sends.cancel("t");
    assert.equal(first.aborted, false, "gia' in partenza");
    sends.phase("t", "held");
    assert.equal(sends.getState().t, "held");
    sends.cancel("t");
    assert.equal(first.aborted, true);
    sends.end("t");
    sends.phase("t", "held");
    assert.deepEqual(Object.keys(sends.getState()), ["u"]);
    assert.equal(sends.begin("t").aborted, false);
  });
});

describe("risposta al dialogo di avvio", () => {
  /** Un terminale che mostra `frames` uno per lettura, poi l'ultimo. */
  function terminal(frames) {
    const steps = [];
    return {
      steps,
      deps: (answers) => ({
        screen: () => (frames.length > 1 ? frames.shift() : frames[0]),
        step: async (screen) => {
          steps.push(screen.join("|"));
          return answers.shift();
        },
        wait: async () => {},
      }),
    };
  }

  it("conferma dopo aver visto la selezione spostata e lo schermo fermo", async () => {
    const t = terminal([["no"], ["no"], ["a meta'"], ["si"], ["si"]]);
    await answerStartupDialog(t.deps(["moved", "confirmed"]));
    assert.deepEqual(t.steps, ["no", "si"]);
  });

  it("non preme altri tasti se lo schermo non cambia o il terminale non c'e'", async () => {
    const still = terminal([["no"]]);
    await assert.rejects(answerStartupDialog(still.deps(["moved", "confirmed"])), /rispondi nel terminale/);
    assert.deepEqual(still.steps, ["no"]);
    const gone = terminal([null]);
    await assert.rejects(answerStartupDialog(gone.deps([])), /rispondi nel terminale/);
    assert.deepEqual(gone.steps, []);
  });
});
