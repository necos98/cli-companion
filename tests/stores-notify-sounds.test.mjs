import { describe, it } from "node:test";
import assert from "node:assert/strict";
import {
  INITIAL_NOTIFY_SOUNDS,
  createNotifySoundsStore,
  draftDiscarded,
  draftReady,
  isRecording,
  recordingStarted,
  recordingStopped,
  slotBusy,
  slotFailed,
  slotRestored,
  slotSaved,
  slotSettled,
  soundsLoadFailed,
  soundsLoaded,
} from "../src/stores/notifySounds.ts";

const DRAFT = { wav: new Uint8Array([1, 2, 3]), durationMs: 1200 };
const DEFAULT_SOUNDS = {
  ding: null,
  attention: null,
  completion: null,
  completion_notifications: { group: true, goal: false, milestone: true, sound: true },
};
const CUSTOM_DING = { ...DEFAULT_SOUNDS, ding: { duration_ms: 1200 } };

describe("suoni di notifica: stato della pagina", () => {
  it("parte dai suoni predefiniti, non ancora letti", () => {
    assert.deepEqual(INITIAL_NOTIFY_SOUNDS.sounds, DEFAULT_SOUNDS);
    assert.equal(INITIAL_NOTIFY_SOUNDS.loaded, false);
    assert.equal(isRecording(INITIAL_NOTIFY_SOUNDS), false);
  });

  it("la lettura sostituisce i suoni e toglie l'errore; un errore uguale non cambia lo stato", () => {
    const failed = soundsLoadFailed(INITIAL_NOTIFY_SOUNDS, "disco");
    assert.equal(soundsLoadFailed(failed, "disco"), failed);
    const loaded = soundsLoaded(failed, CUSTOM_DING);
    assert.deepEqual([loaded.sounds, loaded.loaded, loaded.loadError], [CUSTOM_DING, true, null]);
  });

  it("una bozza pronta toglie errore e attesa, solo nel suo suono", () => {
    const busy = slotBusy(slotFailed(INITIAL_NOTIFY_SOUNDS, "ding", "vecchio"), "ding");
    assert.deepEqual(busy.slots.ding, { draft: null, error: null, busy: true, recordingSince: null });
    const ready = draftReady(busy, "ding", DRAFT);
    assert.equal(ready.slots.ding.draft, DRAFT);
    assert.equal(ready.slots.ding.busy, false);
    assert.equal(ready.slots.attention, INITIAL_NOTIFY_SOUNDS.slots.attention);
  });

  it("un errore tiene la bozza e il suono salvato di prima", () => {
    const ready = soundsLoaded(draftReady(INITIAL_NOTIFY_SOUNDS, "ding", DRAFT), CUSTOM_DING);
    const failed = slotFailed(slotBusy(ready, "ding"), "ding", "Il suono dura più di 8 secondi.");
    assert.equal(failed.slots.ding.draft, DRAFT);
    assert.equal(failed.slots.ding.error, "Il suono dura più di 8 secondi.");
    assert.equal(failed.slots.ding.busy, false);
    assert.equal(failed.sounds, CUSTOM_DING);
  });

  it("un salvataggio non riuscito chiude l'attesa e tiene la registrazione da confermare, senza errore accanto", () => {
    const busy = slotBusy(draftReady(INITIAL_NOTIFY_SOUNDS, "ding", DRAFT), "ding");
    const settled = slotSettled(busy, "ding");
    assert.deepEqual(settled.slots.ding, { draft: DRAFT, error: null, busy: false, recordingSince: null });
    assert.equal(settled.sounds, INITIAL_NOTIFY_SOUNDS.sounds);
    assert.equal(slotSettled(settled, "ding"), settled);
  });

  it("ripristinare il predefinito aggiorna i suoni e lascia la registrazione da confermare", () => {
    const state = slotBusy(soundsLoaded(draftReady(INITIAL_NOTIFY_SOUNDS, "ding", DRAFT), CUSTOM_DING), "ding");
    const restored = slotRestored(state, "ding", DEFAULT_SOUNDS);
    assert.deepEqual(restored.sounds, DEFAULT_SOUNDS);
    assert.equal(restored.slots.ding.draft, DRAFT);
    assert.equal(restored.slots.ding.busy, false);
  });

  it("salvare aggiorna i suoni e chiude la registrazione da confermare del solo suono toccato", () => {
    let state = draftReady(INITIAL_NOTIFY_SOUNDS, "ding", DRAFT);
    state = draftReady(state, "attention", DRAFT);
    const saved = slotSaved(slotBusy(state, "ding"), "ding", CUSTOM_DING);
    assert.equal(saved.sounds, CUSTOM_DING);
    assert.deepEqual(saved.slots.ding, { draft: null, error: null, busy: false, recordingSince: null });
    assert.equal(saved.slots.attention.draft, DRAFT);
    assert.equal(draftDiscarded(saved, "attention").slots.attention.draft, null);
  });

  it("una registrazione alla volta; fermarla o un errore la chiudono", () => {
    const started = recordingStarted(INITIAL_NOTIFY_SOUNDS, "attention", 1000);
    assert.equal(started.slots.attention.recordingSince, 1000);
    assert.equal(isRecording(started), true);
    assert.equal(recordingStarted(started, "ding", 2000), started);
    assert.equal(isRecording(recordingStopped(started, "attention")), false);
    const failed = slotFailed(started, "attention", "Permesso del microfono negato.");
    assert.equal(failed.slots.attention.recordingSince, null);
    assert.equal(recordingStopped(INITIAL_NOTIFY_SOUNDS, "ding"), INITIAL_NOTIFY_SOUNDS);
  });

  it("l'archivio notifica solo i cambi", () => {
    const store = createNotifySoundsStore();
    let notified = 0;
    store.subscribe(() => notified++);
    store.draftDiscarded("ding");
    store.recordingStopped("ding");
    assert.equal(notified, 0);
    store.busy("ding");
    store.busy("ding");
    store.draftReady("ding", DRAFT);
    store.saved("ding", CUSTOM_DING);
    store.settled("ding");
    assert.equal(notified, 3);
    assert.deepEqual(store.getState().sounds, CUSTOM_DING);
  });
});
