import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { parseDiff } from "../src/lib/gitDiff.ts";

const kinds = (diff) => parseDiff(diff).map((l) => l.kind);

describe("gitDiff: parseDiff", () => {
  it("diff vuoto: nessuna riga", () => {
    assert.deepEqual(parseDiff(""), []);
  });

  it("intestazione, blocchi, aggiunte, rimozioni, contesto e nota", () => {
    const diff = [
      "diff --git a/f.ts b/f.ts",
      "index 111..222 100644",
      "--- a/f.ts",
      "+++ b/f.ts",
      "@@ -1,3 +1,3 @@ fn",
      " uguale",
      "-vecchia",
      "+nuova",
      "\\ No newline at end of file",
      "",
    ].join("\n");
    assert.deepEqual(kinds(diff), ["meta", "meta", "meta", "meta", "hunk", "context", "del", "add", "note"]);
  });

  it("dentro un blocco +++ e --- sono righe del file, non intestazioni", () => {
    assert.deepEqual(kinds(["@@ -1 +1 @@", "--- riga", "+++ riga"].join("\n")), ["hunk", "del", "add"]);
  });

  it("un secondo file torna all'intestazione", () => {
    const diff = [
      "diff --git a/a b/a",
      "@@ -1 +1 @@",
      "+x",
      "diff --git a/b b/b",
      "--- a/b",
      "+++ b/b",
      "@@ -1 +1 @@",
      "-y",
    ].join("\n");
    assert.deepEqual(kinds(diff), ["meta", "hunk", "add", "meta", "meta", "meta", "hunk", "del"]);
  });

  it("fine riga CRLF: il testo non porta il \\r e la riga vuota resta contesto", () => {
    const lines = parseDiff("@@ -1 +1 @@\r\n+a\r\n\r\n");
    assert.deepEqual(
      lines.map((l) => l.text),
      ["@@ -1 +1 @@", "+a", ""],
    );
    assert.equal(lines[2].kind, "context");
  });

  it("file binario: solo intestazione", () => {
    assert.deepEqual(kinds("diff --git a/i.png b/i.png\nBinary files differ"), ["meta", "meta"]);
  });
});
