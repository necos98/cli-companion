import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { groupActivity } from "../src/lib/groupActivity.ts";
import { JUST_FINISHED_MS, RECENTLY_FINISHED_MS } from "../src/lib/workspaceActivity.ts";

const NOW = 1_800_000_000_000;
const MINUTE = 60_000;

const SIGNALS = {
  working: { working: true, finishedAt: null },
  "just-finished": { working: false, finishedAt: NOW - MINUTE },
  "recently-finished": { working: false, finishedAt: NOW - JUST_FINISHED_MS },
  none: { working: false, finishedAt: null },
};

/** Pallino di un gruppo con un workspace per ciascuno degli stati dati. */
function dotOf(states, now = NOW) {
  const members = states.map((state, i) => ({ id: `${state}-${i}` }));
  const signals = Object.fromEntries(members.map(({ id }, i) => [id, SIGNALS[states[i]]]));
  return groupActivity(members, signals, now);
}

describe("pallino del gruppo: precedenza", () => {
  // Tutte le combinazioni di stati presenti nel gruppo, con e senza un workspace fermo, in entrambi gli ordini.
  const combinations = [
    [[], null],
    [["recently-finished"], "recently-finished"],
    [["just-finished"], "just-finished"],
    [["working"], "working"],
    [["just-finished", "recently-finished"], "just-finished"],
    [["working", "recently-finished"], "working"],
    [["working", "just-finished"], "working"],
    [["working", "just-finished", "recently-finished"], "working"],
  ];
  for (const [states, expected] of combinations) {
    it(`${states.join(" + ") || "nessun pallino"} → ${expected ?? "nessuno"}`, () => {
      for (const members of [states, [...states].reverse(), [...states, "none"], ["none", ...states]]) {
        assert.equal(dotOf(members)?.state ?? null, expected, members.join(", "));
      }
    });
  }

  it("un workspace appena finito che lavora ancora conta per il pallino che mostra, quello pulsante", () => {
    const signals = { a: { working: true, finishedAt: NOW - MINUTE } };
    assert.equal(groupActivity([{ id: "a" }], signals, NOW).state, "just-finished");
  });

  it("un workspace senza segnali non ha pallino", () => {
    assert.equal(groupActivity([{ id: "nuovo" }], {}, NOW), null);
  });
});

describe("pallino del gruppo: parole", () => {
  it("dice quanti workspace sono in ciascuno stato, al singolare e al plurale", () => {
    assert.equal(dotOf(["working"]).label, "1 workspace al lavoro");
    assert.equal(
      dotOf(["recently-finished", "working", "just-finished", "working", "none"]).label,
      "2 workspace al lavoro, 1 appena finito, 1 finito da poco",
    );
    assert.equal(
      dotOf(["just-finished", "just-finished", "recently-finished", "recently-finished"]).label,
      "2 workspace appena finiti, 2 finiti da poco",
    );
  });
});

describe("pallino del gruppo: il tempo che passa", () => {
  const members = [{ id: "a" }, { id: "b" }];
  const signals = { a: { working: false, finishedAt: NOW }, b: { working: false, finishedAt: null } };
  const stateAfter = (ms) => groupActivity(members, signals, NOW + ms)?.state ?? null;

  it("cambia allo scadere dei 5 minuti e sparisce allo scadere delle 24 ore, con gli stessi segnali", () => {
    assert.equal(stateAfter(JUST_FINISHED_MS - 1), "just-finished");
    assert.equal(stateAfter(JUST_FINISHED_MS), "recently-finished");
    assert.equal(stateAfter(RECENTLY_FINISHED_MS - 1), "recently-finished");
    assert.equal(stateAfter(RECENTLY_FINISHED_MS), null);
  });
});
