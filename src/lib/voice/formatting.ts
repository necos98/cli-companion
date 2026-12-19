// La formattazione Markdown di un testo: segni che danno solo la forma, e che a voce si possono tacere. Nel dubbio un
// segno non è formattazione. Puro.

/** Citazioni ed elenchi: il segno, uno spazio e qualcosa dopo. */
const LINE_MARKER_RE = /^[ \t]*(?:>[ \t]+)*(?:[-*+•][ \t]+)?(?=\S)/;
const QUOTE_RE = /^[ \t]*>/;
const EMPTY_QUOTE_RE = /^[ \t]*>[ \t]*$/;
/** Una riga di soli `***` (separatore) o `===` (sotto un titolo). */
const RULE_RE = /^[ \t]*(?:\*{3,}|={3,})[ \t]*$/;
/** Una cella della riga di trattini che fa di alcune righe una tabella. */
const TABLE_RULE_CELL_RE = /^\s*:?-+:?\s*$/;
/**
 * Grassetti, corsivi e barrati: segni uguali attorno a parole. `log*` e `*.ts` non lo sono.
 * La punteggiatura dopo la chiusura ha un limite perché un testo di soli segni non rallenti la ricerca.
 */
const EMPHASIS_RE =
  /(?<=^|[\s("'«“‘[{_*~—–])(\*{1,3}|~~)(?![\s*~/\\.<>=|^?-])([^*~\n]+)(?<![\s/\\<>=|^-])\1(?=[_*~.,:;!?)\]}"'»”’…—–]{0,8}(?:\s|$))/gmu;
const ARROW_RE = /->/g;
/** L'inizio di un titolo, `## `, con qualcosa dopo; e la sua chiusura facoltativa, ` ##`. */
const HEADING_RE = /^ {0,3}#{1,6}[ \t]+(?=\S)/;
const HEADING_END_RE = /[ \t]#+$/;

/** Toglie il segno a inizio riga; una citazione vuota lo è solo dentro una citazione. */
function withoutLineMarker(line: string, index: number, lines: readonly string[]): string {
  if (RULE_RE.test(line)) return "";
  if (EMPTY_QUOTE_RE.test(line)) return QUOTE_RE.test(lines[index - 1] ?? "") ? "" : line;
  return line.replace(LINE_MARKER_RE, "");
}

const cells = (line: string): string[] => line.trim().replace(/^\|/, "").replace(/\|$/, "").split("|");

/** Toglie le barre delle tabelle: un'intestazione, la riga dei trattini, e righe con le stesse celle. */
function withoutTables(lines: readonly string[]): string[] {
  const out: string[] = [];
  /** Le celle della tabella in corso; zero fuori da una tabella. */
  let columns = 0;
  lines.forEach((line, index) => {
    const row = line.includes("|") ? cells(line) : [];
    if (row.length === 0 || row.length !== columns) {
      const rule = lines[index + 1] ?? "";
      const ruleCells = rule.includes("|") ? cells(rule) : [];
      const heading = ruleCells.length === row.length && ruleCells.every((cell) => TABLE_RULE_CELL_RE.test(cell));
      columns = heading ? row.length : 0;
    }
    out.push(columns > 0 ? row.join(" ") : line);
  });
  return out;
}

/** Toglie i `#` di un titolo; una riga con una barra può essere di una tabella, e allora il suo `#` è una cella. */
function withoutHeadingMark(line: string): string {
  if (line.includes("|") || !HEADING_RE.test(line)) return line;
  return line.replace(HEADING_RE, "").trimEnd().replace(HEADING_END_RE, "");
}

/** Il testo senza i `#` dei titoli: quelli che restano fanno parte di ciò che dice. */
export const withoutHeadingMarks = (text: string): string => text.split(/\r?\n/).map(withoutHeadingMark).join("\n");

/** Il testo senza gli altri segni di formattazione: quelli che restano fanno parte di ciò che dice. */
export function withoutFormatting(text: string): string {
  const lines = text.split(/\r?\n/).map(withoutLineMarker);
  return (
    withoutTables(lines)
      .join("\n")
      .replace(ARROW_RE, " ")
      // Due volte: un grassetto può contenere un corsivo.
      .replace(EMPHASIS_RE, "$2")
      .replace(EMPHASIS_RE, "$2")
  );
}
