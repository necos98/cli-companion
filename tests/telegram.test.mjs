import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { accountLabel, msToExpiry, needsToken, pairingLink } from "../src/lib/telegram.ts";
import { INITIAL_TELEGRAM, createTelegramStore, loadFailed, statusReceived } from "../src/stores/telegram.ts";

const ALERTS = { task_done: true, task_failed: true, question: true, waiting: true, proposal: true };

const status = (patch = {}) => ({
  revision: 1,
  health: "online",
  bot: "esempio_bot",
  account: null,
  pairing: null,
  pairing_ended: null,
  alerts: ALERTS,
  remote_permissions: false,
  remote_chat: false,
  blocked: false,
  ...patch,
});

describe("telegram: regole della pagina", () => {
  it("chiede il token senza bot o quando quello salvato non funziona", () => {
    assert.equal(needsToken(status({ bot: null, health: "off" })), true);
    assert.equal(needsToken(status({ health: "token_rejected" })), true);
    assert.equal(needsToken(status({ health: "token_unavailable" })), true);
    for (const health of ["connecting", "online", "offline", "busy_elsewhere"]) {
      assert.equal(needsToken(status({ health })), false, health);
    }
  });

  it("il link apre la chat del bot con il codice", () => {
    assert.equal(pairingLink("esempio_bot", "ABCD2345"), "https://t.me/esempio_bot?start=ABCD2345");
  });

  it("un account si riconosce da nome, nome utente e id", () => {
    assert.equal(accountLabel({ user_id: 7, name: "Ada", username: "ada_prova" }), "Ada (@ada_prova) · id 7");
    assert.equal(accountLabel({ user_id: 7, name: "", username: null }), "Senza nome · id 7");
  });

  it("la scadenza passata non dà attese negative", () => {
    const pairing = { step: "waiting", code: "ABCD2345", attempts_left: 5, expires_at: 1000 };
    assert.equal(msToExpiry(pairing, 400), 600);
    assert.equal(msToExpiry(pairing, 5000), 0);
  });
});

describe("telegram: archivio", () => {
  it("una risposta vecchia arrivata dopo un evento non lo cancella", () => {
    const online = statusReceived(INITIAL_TELEGRAM, status({ revision: 5 }));
    assert.equal(statusReceived(online, status({ revision: 4, health: "connecting" })), online);
    assert.equal(statusReceived(online, status({ revision: 6, health: "offline" })).status.health, "offline");
  });

  it("uno stato letto toglie l'errore di lettura, un errore non toglie lo stato", () => {
    const failed = loadFailed(INITIAL_TELEGRAM, "non disponibile");
    assert.equal(failed.loadError, "non disponibile");
    assert.equal(statusReceived(failed, status()).loadError, null);
    const store = createTelegramStore();
    store.statusReceived(status());
    store.loadFailed("x");
    assert.equal(store.getState().status.bot, "esempio_bot");
  });
});
