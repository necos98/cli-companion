// Segni che nel testo detto restano muti e che cambiano il senso: il cancelletto (`C#`) e il meno tipografico (`−5`).
// Nel dubbio un segno è muto. Puro.

import { withoutHeadingMarks } from "./formatting.ts";

/** `#12` è il numero di una richiesta: si capisce anche senza il segno. */
const HASH_RE = /#(?!\d)/;

/** U+2212, il segno meno: la voce non lo pronuncia mai. */
const MINUS_SIGN = "\u2212";

/**
 * Un trattino medio o lungo che fa da segno meno: `–5`, `(—.5)`, `–**5**`. Non quello di un intervallo (`3–5`), né la
 * pausa fra due parole.
 */
const DASH_AS_MINUS_RE = /[\u2013\u2014](?<![\p{L}\p{N}]\p{M}*.)[*_~]*\.?\p{N}/u;

/** Il testo, ancora con la sua formattazione, ha un segno che a voce non si sente. */
export const hasSilentSign = (text: string): boolean =>
  HASH_RE.test(withoutHeadingMarks(text)) || text.includes(MINUS_SIGN) || DASH_AS_MINUS_RE.test(text);
