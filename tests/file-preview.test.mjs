import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { clipLine, gutterDigits, MAX_LINE_CHARS, openButton, splitLines } from "../src/lib/filePreview.ts";

describe("filePreview: splitLines", () => {
  it("divide LF e CRLF allo stesso modo", () => {
    assert.deepEqual(splitLines("a\nb\nc"), ["a", "b", "c"]);
    assert.deepEqual(splitLines("a\r\nb\r\nc"), ["a", "b", "c"]);
  });

  it("l'a-capo finale non aggiunge una riga vuota", () => {
    assert.deepEqual(splitLines("a\nb\n"), ["a", "b"]);
    assert.deepEqual(splitLines("a\r\nb\r\n"), ["a", "b"]);
  });

  it("tiene le righe vuote in mezzo e una finale doppia", () => {
    assert.deepEqual(splitLines("a\n\nb"), ["a", "", "b"]);
    assert.deepEqual(splitLines("a\n\n"), ["a", ""]);
  });

  it("un file vuoto non ha righe; un solo a-capo ne ha una vuota", () => {
    assert.deepEqual(splitLines(""), []);
    assert.deepEqual(splitLines("\n"), [""]);
  });
});

describe("filePreview: clipLine e gutterDigits", () => {
  it("taglia solo le righe oltre il tetto", () => {
    assert.equal(clipLine("abc", 5), "abc");
    assert.equal(clipLine("abcde", 5), "abcde");
    assert.equal(clipLine("abcdef", 5), "abcde…");
    assert.equal(clipLine("x".repeat(MAX_LINE_CHARS)).length, MAX_LINE_CHARS);
    assert.equal(clipLine("x".repeat(MAX_LINE_CHARS + 1)).length, MAX_LINE_CHARS + 1);
  });

  it("conta le cifre del numero piu' alto", () => {
    assert.equal(gutterDigits(0), 1);
    assert.equal(gutterDigits(9), 1);
    assert.equal(gutterDigits(10), 2);
    assert.equal(gutterDigits(12345), 5);
  });
});

describe("filePreview: openButton", () => {
  it("una cartella non ha il pulsante Apri", () => {
    assert.equal(openButton(undefined), null);
  });

  it("un file che il backend apre ha il pulsante attivo", () => {
    assert.deepEqual(openButton(true), {
      label: "Apri",
      title: "Apri con l'app predefinita del sistema",
      disabled: false,
    });
  });

  it("un altro tipo di file ha il pulsante disattivato con il motivo, anche nel nome accessibile", () => {
    const button = openButton(false);
    assert.equal(button.disabled, true);
    assert.match(button.title, /non si apre da qui.*Mostra nella cartella/);
    assert.ok(button.label.startsWith("Apri") && button.label.includes(button.title));
  });
});
