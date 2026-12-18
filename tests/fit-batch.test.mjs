import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { FIT_INTERVAL_MS, createFitBatch } from "../src/lib/fitBatch.ts";

/** Fotogrammi, attese e orologio guidati dal test. */
function harness() {
  const frames = [];
  const waits = [];
  const errors = [];
  let clock = 1000;
  const batch = createFitBatch({
    frame: (run) => frames.push(run),
    wait: (run, ms) => waits.push({ run, at: clock + ms }),
    now: () => clock,
    onError: (err) => errors.push(err),
  });
  return {
    batch,
    errors,
    frames,
    /** Esegue i fotogrammi chiesti finora. */
    paint: () => frames.splice(0).forEach((run) => run()),
    advance(ms) {
      clock += ms;
      const due = waits.filter((w) => w.at <= clock);
      due.forEach((w) => waits.splice(waits.indexOf(w), 1));
      due.forEach((w) => w.run());
    },
  };
}

/** Un terminale finto che annota in `log` quando viene misurato e ridimensionato. */
const target = (log, name, size = { cols: 80, rows: 24 }) => ({
  measure: () => {
    log.push(`misura ${name}`);
    return size;
  },
  apply: ({ cols, rows }) => log.push(`applica ${name} ${cols}x${rows}`),
});

describe("ridimensionamento raggruppato", () => {
  it("misura tutti i terminali prima di toccarne uno, una volta ciascuno", () => {
    const { batch, frames, paint } = harness();
    const log = [];
    const a = target(log, "a");
    const b = target(log, "b", { cols: 100, rows: 30 });
    batch.schedule(a);
    batch.schedule(b);
    batch.schedule(a);
    assert.equal(frames.length, 1, "un solo fotogramma");
    assert.deepEqual(log, [], "niente prima del fotogramma");
    paint();
    assert.deepEqual(log, ["misura a", "misura b", "applica a 80x24", "applica b 100x30"]);
  });

  it("richieste continue: una passata per intervallo, e l'ultima misura si applica", () => {
    const { batch, frames, paint, advance } = harness();
    const applied = [];
    let cols = 80;
    const t = { measure: () => ({ cols, rows: 24 }), apply: (size) => applied.push(size.cols) };
    batch.schedule(t);
    paint();
    for (cols = 81; cols <= 85; cols += 1) batch.schedule(t);
    cols = 85;
    assert.equal(frames.length, 0, "troppo presto: si aspetta");
    advance(FIT_INTERVAL_MS - 1);
    assert.equal(frames.length, 0);
    advance(1);
    paint();
    assert.deepEqual(applied, [80, 85]);
  });

  it("passato l'intervallo si riparte subito dal prossimo fotogramma", () => {
    const { batch, frames, paint, advance } = harness();
    const log = [];
    batch.schedule(target(log, "a"));
    paint();
    advance(FIT_INTERVAL_MS);
    batch.schedule(target(log, "b"));
    assert.equal(frames.length, 1);
  });

  it("chi non si può misurare (nascosto) o è stato tolto non si tocca", () => {
    const { batch, paint } = harness();
    const log = [];
    const gone = target(log, "tolto");
    batch.schedule(target(log, "nascosto", null));
    batch.schedule(gone);
    batch.cancel(gone);
    paint();
    assert.deepEqual(log, ["misura nascosto"]);
  });

  it("un terminale che fallisce non ferma gli altri", () => {
    const { batch, errors, paint } = harness();
    const log = [];
    batch.schedule({ measure: () => assert.fail("smontato"), apply: () => log.push("mai") });
    batch.schedule(target(log, "b"));
    paint();
    assert.deepEqual(log, ["misura b", "applica b 80x24"]);
    assert.equal(errors.length, 1);
  });
});
