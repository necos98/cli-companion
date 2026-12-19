// Ciò che sembra un percorso ma di cui si dicono tutte le parti: i numeri e le misure separati da barre ("3/4/2026",
// "1.5/2kg", "HTTP/1.1") e le coppie, anche a fine frase o in corsivo ("e/o", "sì/no.", "_e/o_"). Puro.

/** Solo numeri, anche fra trattini bassi, con il punto di fine frase e ciò che segue i due punti ("1/2:30"). */
const NUMBERS_RE = /^_*\d+(?:\.\d+)*_*(?:\/_*\d+(?:\.\d+)*_*)+\/?\.*_*(?::\d+){0,2}$/;
const INTEGER_PAIR_RE = /^(\d+)\/(\d+)\/?([.:].*)?$/;
/** Due parti senza punti né trattini bassi, poi il punto di fine frase e ciò che segue i due punti. */
const PAIR_RE = /^([^._:~\\/]+)[\\/]([^._:\\/]+)[\\/]?(\.*)((?::\d+){0,2})$/;
/** La prima di almeno due parti comincia con un numero o una versione: "3-4/5/2026", "v1.2/v1.3", ma non "4/". */
const STARTS_WITH_NUMBER_RE = /^v?\d[^\\/]*[\\/]\.*[^.:\\/]/i;
/** L'ultima parte è un numero o una versione: "HTTP/1.1", "release/v1.5.0." */
const ENDS_WITH_NUMBER_RE = /[\\/] ?v?\d+(?:\.\d+)*[\\/]?\.*(?::\d+){0,2}$/i;
/** Una parte di soli punti nel mezzo (`1/../b`): la voce non li direbbe, e il percorso finisce comunque dove si sente. */
const INNER_DOTS_RE = /[\\/]\.+[\\/]/;
const ABSOLUTE_RE = /^(?:[A-Za-z]:|[\\/~.])/;

const OPENING_RE = /^_+/;
const CLOSING_RE = /(?<!_)_+(?=\.*(?::\d+){0,2}$)/;
const UNDERSCORES_RE = /_+/g;
/** Un gruppo di trattini bassi, oppure la riga vuota che chiude un paragrafo. */
const RUN_OR_BREAK_RE = /_+|\n[^\S\n]*\n/g;
const WORD_RE = /[\p{L}\p{N}]/u;
const INK_RE = /\S/;

export const isAbsolute = (path: string): boolean => ABSOLUTE_RE.test(path);

/** Le due parti di una coppia ("e/o", "src/lib."), senza riga e colonna; `null` se `path` non lo è. */
export const spokenPair = (path: string): string | null =>
  PAIR_RE.test(path) ? path.replace(PAIR_RE, "$1 $2$3") : null;

/** Un gruppo relativo che comincia o finisce con un numero: una data, una misura, una versione. */
const hasNumberAtEdge = (group: string): boolean =>
  !isAbsolute(group) &&
  !INNER_DOTS_RE.test(group) &&
  (STARTS_WITH_NUMBER_RE.test(group) || ENDS_WITH_NUMBER_RE.test(group));

/**
 * Dove cominciano i gruppi di trattini bassi che aprono o chiudono un corsivo o un grassetto: ognuno ha il suo compagno
 * nello stesso paragrafo. Quello di `_drafts/a` non lo ha: è del nome.
 */
export function emphasisUnderscores(text: string): ReadonlySet<number> {
  const marks = new Set<number>();
  let open: number[] = [];
  for (const { 0: run, index } of text.matchAll(RUN_OR_BREAK_RE)) {
    if (!run.startsWith("_")) {
      open = [];
      continue;
    }
    const before = text.charAt(index - 1);
    const after = text.charAt(index + run.length);
    const opening = INK_RE.test(before) && !WORD_RE.test(after) ? open.pop() : undefined;
    if (opening !== undefined) marks.add(opening).add(index);
    else if (!WORD_RE.test(before) && INK_RE.test(after)) open.push(index);
  }
  return marks;
}

/** Il percorso senza i trattini bassi del corsivo in cui sta; `null` se non ne ha. */
function withoutEmphasis(path: string, isMark: (index: number) => boolean): string | null {
  const closing = CLOSING_RE.exec(path);
  const closes = closing !== null && isMark(closing.index);
  const opens = path.startsWith("_") && isMark(0);
  if (!opens && !closes) return null;
  // `_e_/_o_`: ogni parte ha i suoi. In `__tests__/a` invece sono del nome.
  if (opens && closes) return path.replace(UNDERSCORES_RE, (run, index: number) => (isMark(index) ? "" : run));
  return path.replace(opens ? OPENING_RE : CLOSING_RE, "");
}

/**
 * Tutte le parti di `path`, se è una coppia o se comincia o finisce con un numero; `null` se è un percorso. `isMark`
 * dice se i trattini bassi che cominciano in quel punto del percorso sono di un corsivo.
 */
export function spokenGroup(path: string, isMark: (index: number) => boolean): string | null {
  if (NUMBERS_RE.test(path)) {
    // Una data si dice com'è scritta: la voce la riconosce. Di due interi la barra non serve.
    return path.replace(UNDERSCORES_RE, "").replace(INTEGER_PAIR_RE, "$1 $2$3");
  }
  const bare = withoutEmphasis(path, isMark);
  const group = bare ?? path;
  const written = group.replace(UNDERSCORES_RE, " ").trim();
  const numeric = hasNumberAtEdge(written);
  // Di "src/lib:12" riga e colonna non si dicono; "1/a:30" e una coppia in corsivo si dicono per intero.
  if (PAIR_RE.test(group)) return bare !== null || numeric ? group.replace(PAIR_RE, "$1 $2$3$4") : spokenPair(group);
  return numeric ? written : null;
}
