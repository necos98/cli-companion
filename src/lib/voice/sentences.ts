// Divide in frasi una risposta che sta ancora arrivando, così la voce parte dalla prima senza aspettare l'ultima. Puro.

/** Una frase più lunga si spezza a una virgola o a uno spazio: la voce la prepara tutta prima di cominciare. */
const SENTENCE_MAX = 240;
const FENCE_RE = /```|~~~/g;
/** Parole che finiscono con un punto senza chiudere la frase. */
const ABBREVIATION_RE = /(?:^|[\s(])(?:es|ecc|cfr|pag|art|n|nr|sig|dott|ing|prof|vs|ca|min|max)\.$/i;
/** "1." a inizio riga: il numero di un elenco. */
const LIST_NUMBER_RE = /(?:^|\n)\s*\d{1,3}\.$/;

export interface Split {
  /** Frasi complete, come sono scritte. */
  sentences: string[];
  /** Da dove continuare. */
  next: number;
}

/** Dove finisce la prima frase di `text` a partire da `from`; `null` se non è ancora finita. */
function endOfSentence(text: string, from: number): number | null {
  const ends = /[.!?…]+["'»”)\]*_]*(?=\s)|\n+/g;
  ends.lastIndex = from;
  for (let match = ends.exec(text); match; match = ends.exec(text)) {
    const end = match.index + match[0].length;
    const sentence = text.slice(from, end);
    // Dentro un blocco di codice nulla chiude una frase, finché il blocco non è chiuso.
    if ((sentence.match(FENCE_RE)?.length ?? 0) % 2 === 1) continue;
    if (sentence.trim() === "") continue;
    if (ABBREVIATION_RE.test(sentence) || LIST_NUMBER_RE.test(sentence)) continue;
    return end;
  }
  return null;
}

/** Spezza una frase troppo lunga. */
function pieces(sentence: string): string[] {
  const out: string[] = [];
  let rest = sentence.trim();
  while (rest.length > SENTENCE_MAX && !rest.startsWith("```") && !rest.startsWith("~~~")) {
    const head = rest.slice(0, SENTENCE_MAX);
    const comma = Math.max(head.lastIndexOf(", "), head.lastIndexOf("; "), head.lastIndexOf(": ")) + 1;
    const cut = comma > SENTENCE_MAX / 2 ? comma : head.lastIndexOf(" ");
    const at = cut > 0 ? cut : SENTENCE_MAX;
    out.push(rest.slice(0, at).trim());
    rest = rest.slice(at).trim();
  }
  if (rest !== "") out.push(rest);
  return out;
}

/** Le frasi di `text` da `from` in poi; `done`: non arriverà altro, quindi anche l'ultima è completa. */
export function splitSentences(text: string, from: number, done: boolean): Split {
  const sentences: string[] = [];
  let next = from;
  for (let end = endOfSentence(text, next); end !== null; end = endOfSentence(text, next)) {
    sentences.push(...pieces(text.slice(next, end)));
    next = end;
  }
  if (done && next < text.length) {
    sentences.push(...pieces(text.slice(next)));
    next = text.length;
  }
  return { sentences, next };
}
