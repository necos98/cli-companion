// fase 4a: chat. Stato del composer, modalita' e controlli (con il motivo
// quando l'agente non li cambia a sessione aperta), bozze per tab.
import { describe, it } from "node:test";
import assert from "node:assert/strict";
import {
  MODE_OPTIONS,
  composerPlaceholder,
  composerState,
  controlState,
  effortChoices,
  effortLabel,
  modeOption,
  modelLabel,
  sessionMode,
  supportedEffort,
} from "../src/lib/chatComposer.ts";
import { EMPTY_DRAFT, createChatDrafts, textAfterSend } from "../src/lib/chatDrafts.ts";

const base = {
  text: "",
  attachments: [],
  ready: true,
  closed: false,
  awaitingTerminal: false,
  awaitingReply: false,
  awaitingCard: false,
  dialogOpen: false,
  working: false,
  sending: false,
  canInterrupt: true,
};
const att = (status, id) => ({ key: `k-${id ?? status}`, name: "a.png", size: 1, mime: "image/png", status, id });

describe("stato del composer", () => {
  it("si invia con testo o con un allegato pronto", () => {
    assert.equal(composerState(base).canSend, false);
    assert.equal(composerState({ ...base, text: "  " }).canSend, false);
    assert.equal(composerState({ ...base, text: "ciao" }).canSend, true);
    assert.equal(composerState({ ...base, attachments: [att("ready", "att-1")] }).canSend, true);
    assert.equal(composerState({ ...base, attachments: [att("error")] }).canSend, false);
  });

  it("aspetta gli allegati in caricamento e non invia due volte", () => {
    const uploading = composerState({ ...base, text: "ciao", attachments: [att("uploading")] });
    assert.deepEqual([uploading.canSend, uploading.uploading], [false, true]);
    assert.equal(composerState({ ...base, text: "ciao", sending: true }).canSend, false);
  });

  it("Stop al posto di Invia mentre l'agente lavora e il composer e' vuoto", () => {
    assert.equal(composerState({ ...base, working: true }).showStop, true);
    assert.equal(composerState({ ...base, working: true, text: "ancora" }).showStop, false);
    assert.equal(composerState({ ...base, working: true, attachments: [att("ready", "a")] }).showStop, false);
    assert.equal(composerState({ ...base, working: true, canInterrupt: false }).showStop, false);
    assert.equal(composerState({ ...base, working: true, closed: true }).showStop, false);
    // Mentre lavora si puo' comunque scrivere: il messaggio va in coda all'agente.
    assert.equal(composerState({ ...base, working: true, text: "ancora" }).canSend, true);
  });

  it("in sola lettura con il motivo: chat in apertura, sessione finita", () => {
    const opening = composerState({ ...base, ready: false, text: "x" });
    assert.deepEqual([opening.readOnly, opening.canSend], [true, false]);
    assert.equal(opening.blockedReason, "Apertura della chat…");
    const closed = composerState({ ...base, closed: true, text: "x" });
    assert.deepEqual([closed.readOnly, closed.canSend], [true, false]);
    assert.equal(closed.blockedReason, "La sessione è terminata");
    assert.equal(composerState(base).blockedReason, null);
  });

  it("con una risposta da dare nel terminale si scrive ma non si invia", () => {
    const waiting = composerState({ ...base, awaitingTerminal: true, text: "x" });
    assert.deepEqual([waiting.readOnly, waiting.canSend], [false, false]);
    assert.match(waiting.blockedReason, /terminale/);
  });

  it("con una domanda aperta nella chat si scrive ma non si invia, e si dice perche'", () => {
    const asked = composerState({ ...base, awaitingReply: true, text: "x" });
    assert.deepEqual([asked.readOnly, asked.canSend], [false, false]);
    assert.equal(asked.blockedReason, "Rispondi prima alla domanda qui sopra");
  });
});

describe("modalita'", () => {
  it("le quattro modalita' delle impostazioni, dalla piu' restrittiva; solo Accesso completo e' ambra", () => {
    assert.deepEqual(
      MODE_OPTIONS.map((o) => [o.mode, o.label]),
      [
        ["plan", "Solo lettura"],
        ["default", "Chiede per le modifiche"],
        ["accept-edits", "Modifica file"],
        ["bypass", "Accesso completo"],
      ],
    );
    assert.deepEqual(
      MODE_OPTIONS.filter((o) => o.full).map((o) => o.mode),
      ["bypass"],
    );
    assert.equal(modeOption("accept-edits").label, "Modifica file");
  });

  it("worker: quella del workspace; tab interattivo: quella fissata dall'agente; altrimenti ignota", () => {
    assert.equal(sessionMode(true, "accept-edits", "bypass"), "accept-edits");
    assert.equal(sessionMode(false, "accept-edits", "bypass"), "bypass");
    assert.equal(sessionMode(false, "plan", null), null);
    assert.equal(sessionMode(true, undefined, "bypass"), null);
  });
});

describe("controlli del composer", () => {
  it("disattivati con il motivo dell'agente quando non si cambiano a sessione aperta", () => {
    const fixed = { live: false, reason: "L'agente sceglie la modalità all'avvio della sessione" };
    assert.deepEqual(controlState(fixed, "Modalità", null), { disabled: true, title: fixed.reason });
    assert.deepEqual(controlState({ live: false, reason: null }, "Modalità", null), {
      disabled: true,
      title: "Modalità",
    });
  });

  it("attivi se l'agente li cambia, salvo un composer bloccato; in caricamento finche' non si sanno", () => {
    const live = { live: true, reason: null };
    assert.deepEqual(controlState(live, "Modello", null), { disabled: false, title: "Modello" });
    assert.deepEqual(controlState(live, "Modello", "La sessione è terminata"), {
      disabled: true,
      title: "La sessione è terminata",
    });
    assert.equal(controlState(null, "Modello", null).disabled, true);
  });

  it("etichette di modello e ragionamento", () => {
    const models = [{ id: "m-1", label: "Modello Uno", tier: "standard" }];
    assert.equal(modelLabel(models, null), "Modello predefinito");
    assert.equal(modelLabel(models, "m-1"), "Modello Uno");
    assert.equal(modelLabel(models, "altro-id"), "altro-id");
    assert.deepEqual(["low", "medium", "high", "xhigh", "max"].map(effortLabel), [
      "Basso",
      "Medio",
      "Alto",
      "Molto alto",
      "Massimo",
    ]);
    // Un livello che l'agente aggiunge si mostra con il suo nome.
    assert.deepEqual(["off", "minimal", "ultra", "persistent", "future"].map(effortLabel), [
      "Spento",
      "Minimo",
      "Ultra",
      "Persistente",
      "future",
    ]);
  });

  it("per ogni modello solo i livelli che supporta, con il predefinito", () => {
    const level = (id) => ({ id, description: null });
    const controls = {
      effort_levels: ["low", "high", "ultra"].map(level),
      models: [
        { id: "a", label: "A", description: null, efforts: ["low", "ultra"].map(level), default_effort: "ultra" },
        { id: "b", label: "B", description: null, efforts: [], default_effort: "nope" },
      ],
    };
    const ids = (c) => c.levels.map((l) => l.id);
    const own = effortChoices(controls, "a");
    assert.deepEqual([ids(own), own.defaultLevel], [["low", "ultra"], "ultra"]);
    // Senza livelli propri valgono quelli dell'agente; un predefinito fuori elenco si ignora.
    const shared = effortChoices(controls, "b");
    assert.deepEqual([ids(shared), shared.defaultLevel], [["low", "high", "ultra"], null]);
    // Nessun modello scelto, un modello fuori elenco o i controlli ancora da leggere.
    assert.deepEqual(ids(effortChoices(controls, null)), ["low", "high", "ultra"]);
    assert.deepEqual(ids(effortChoices(controls, "altro")), ["low", "high", "ultra"]);
    assert.deepEqual(effortChoices(null, "a"), { levels: [], defaultLevel: null });
    // Cambiando modello il livello scelto resta solo se il nuovo modello lo supporta.
    assert.equal(supportedEffort(own, "ultra"), "ultra");
    assert.equal(supportedEffort(own, "high"), null);
    assert.equal(supportedEffort(own, null), null);
  });

  it("segnaposto per una sessione e per un worker", () => {
    assert.equal(composerPlaceholder("Agente X", null), "Scrivi a Agente X. @ per i file, / per i comandi");
    assert.match(composerPlaceholder("Agente X", "Task"), /worker/);
  });
});

describe("bozze per tab", () => {
  it("si ricordano per tab e una bozza vuota non lascia voci", () => {
    const drafts = createChatDrafts();
    assert.equal(drafts.get("t"), EMPTY_DRAFT);
    drafts.update("t", (d) => ({ ...d, text: "ciao", model: "m-1" }));
    assert.deepEqual(drafts.get("t"), { ...EMPTY_DRAFT, text: "ciao", model: "m-1" });
    assert.equal(drafts.get("u"), EMPTY_DRAFT);
    drafts.update("t", () => EMPTY_DRAFT);
    assert.equal(drafts.get("t"), EMPTY_DRAFT);
  });

  it("forget restituisce l'ultima bozza (per togliere gli allegati mai inviati)", () => {
    const drafts = createChatDrafts();
    drafts.update("t", (d) => ({ ...d, attachments: [att("ready", "att-1")] }));
    assert.equal(drafts.forget("t").attachments[0].id, "att-1");
    assert.equal(drafts.forget("t"), undefined);
  });

  it("avvisa chi ascolta a ogni cambiamento, finché non si toglie", () => {
    const drafts = createChatDrafts();
    const seen = [];
    const off = drafts.subscribe(() => seen.push(drafts.get("t").text));
    drafts.update("t", (d) => ({ ...d, text: "dettato" }));
    drafts.forget("t");
    off();
    drafts.update("t", (d) => ({ ...d, text: "altro" }));
    assert.deepEqual(seen, ["dettato", ""]);
  });

  it("dopo l'invio resta solo ciò che è arrivato nel frattempo", () => {
    assert.equal(textAfterSend("ciao", "ciao"), "");
    assert.equal(textAfterSend("ciao e poi", "ciao"), "e poi");
    assert.equal(textAfterSend("prima ciao", "ciao"), "prima ciao");
  });
});
