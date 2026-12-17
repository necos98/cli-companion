import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { initials } from "../src/lib/initials.ts";

describe("lib/initials", () => {
  it("prende l'iniziale delle prime due parole, separate da spazi, trattini, trattini bassi o punti", () => {
    assert.equal(initials("cli-companion"), "CC");
    assert.equal(initials("Gestionale Expo"), "GE");
    assert.equal(initials("my_app.web"), "MA");
    assert.equal(initials("Città dei bambini"), "CD");
  });

  it("una sola parola dà una sola iniziale, maiuscola", () => {
    assert.equal(initials("lampo"), "L");
    assert.equal(initials("  ériu  "), "É");
  });

  it("vale per ogni alfabeto e per le cifre, senza spezzare i caratteri fuori dal BMP", () => {
    assert.equal(initials("2024 sito"), "2S");
    assert.equal(initials("προϊόν δοκιμή"), "ΠΔ");
    assert.equal(initials("𝒜lpha beta"), "𝒜B");
    assert.equal(initials("e\u0301lan vital"), "ÉV");
  });

  it("senza lettere né cifre restituisce una stringa vuota", () => {
    assert.equal(initials(""), "");
    assert.equal(initials("  -- . _ "), "");
    assert.equal(initials("🚀✨"), "");
  });
});
