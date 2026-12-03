// Diff unificato di un file: classificazione delle righe per colorarle.
// Funzione pura a zero dipendenze, testata con `node --test`.

export type DiffLineKind = "meta" | "hunk" | "add" | "del" | "context" | "note";

export interface DiffLine {
  kind: DiffLineKind;
  text: string;
}

const HUNK_PREFIX = "@@";
const FILE_HEADER_PREFIX = "diff --git ";
const NO_NEWLINE_PREFIX = "\\";

/**
 * Righe del diff di `git show`, ciascuna con il suo tipo. Prima del primo
 * blocco (`@@`) tutto e' intestazione, anche le righe `---` e `+++`; dentro un
 * blocco `+` e `-` sono aggiunte e rimozioni, anche se il testo comincia con
 * `++` o `--`. Un nuovo `diff --git` torna all'intestazione.
 */
export function parseDiff(diff: string): DiffLine[] {
  if (diff === "") return [];
  const lines = diff.split("\n");
  if (lines[lines.length - 1] === "") lines.pop();
  let inHunk = false;
  return lines.map((raw): DiffLine => {
    const text = raw.endsWith("\r") ? raw.slice(0, -1) : raw;
    if (text.startsWith(FILE_HEADER_PREFIX)) {
      inHunk = false;
      return { kind: "meta", text };
    }
    if (text.startsWith(HUNK_PREFIX)) {
      inHunk = true;
      return { kind: "hunk", text };
    }
    if (!inHunk) return { kind: "meta", text };
    if (text.startsWith(NO_NEWLINE_PREFIX)) return { kind: "note", text };
    if (text.startsWith("+")) return { kind: "add", text };
    if (text.startsWith("-")) return { kind: "del", text };
    return { kind: "context", text };
  });
}
