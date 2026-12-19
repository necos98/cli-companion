// Numeri e coppie separati da barre, che sembrano percorsi ma di cui si dicono tutte le parti: "3/4/2026", "1.5/2", e le
// coppie in corsivo o in grassetto con i trattini bassi, "_e/o_". Puro.

/** Solo numeri, anche fra trattini bassi, con il punto di fine frase e ciò che segue i due punti ("1/2:30"). */
const NUMBERS_RE = /^_*\d+(?:\.\d+)*_*(?:\/_*\d+(?:\.\d+)*_*)+\/?\.*_*(?::\d+){0,2}$/;
const INTEGER_PAIR_RE = /^(\d+)\/(\d+)\/?([.:].*)?$/;
/** Due parti senza punti né trattini bassi, poi il punto di fine frase e ciò che segue i due punti. */
const PAIR_RE = /^([^._:\\/]+)[\\/]([^._:\\/]+)[\\/]?(\.*(?::\d+){0,2})$/;

const OPENING_RE = /^_+/;
const CLOSING_RE = /(?<!_)_+(?=\.*(?::\d+){0,2}$)/;
const UNDERSCORES_RE = /_+/g;
/** Un gruppo di trattini bassi, oppure la riga vuota che chiude un paragrafo. */
const RUN_OR_BREAK_RE = /_+|\n[^\S\n]*\n/g;
const WORD_RE = /[\p{L}\p{N}]/u;
const INK_RE = /\S/;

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
 * Tutte le parti di `path`, se sono numeri o una coppia in corsivo; `null` se è un percorso. `isMark` dice se i trattini
 * bassi che cominciano in quel punto del percorso sono di un corsivo.
 */
export function spokenGroup(path: string, isMark: (index: number) => boolean): string | null {
  if (NUMBERS_RE.test(path)) {
    // Una data si dice com'è scritta: la voce la riconosce. Di due interi la barra non serve.
    return path.replace(UNDERSCORES_RE, "").replace(INTEGER_PAIR_RE, "$1 $2$3");
  }
  const bare = withoutEmphasis(path, isMark);
  return bare !== null && PAIR_RE.test(bare) ? bare.replace(PAIR_RE, "$1 $2$3") : null;
}
