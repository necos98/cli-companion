// Cosa vuol dire ciò che si è sentito: la voce dell'assistente rientrata dalle casse, o una decisione dell'utente. Lo
// decide l'app con regole fisse, mai il modello. Puro.

/** Parte delle parole sentite che, nello stesso ordine, l'assistente stava dicendo: oltre, è la sua voce. */
const ECHO_SHARE = 0.6;

const plainWords = (text: string): string[] =>
  text
    .toLowerCase()
    .normalize("NFD")
    .replace(/\p{M}/gu, "")
    .split(/[^\p{L}\p{N}]+/u)
    .filter((word) => word !== "");

/** Quante parole di `a` si ritrovano in `b` nello stesso ordine. */
function wordsInCommon(a: readonly string[], b: readonly string[]): number {
  let previous = new Array<number>(b.length + 1).fill(0);
  for (const word of a) {
    const row = [0];
    for (let j = 1; j <= b.length; j++) {
      row.push(word === b[j - 1] ? previous[j - 1] + 1 : Math.max(previous[j], row[j - 1]));
    }
    previous = row;
  }
  return previous[b.length];
}

/** `heard` è ciò che l'assistente stava dicendo (`spoken`), tornato nel microfono? */
export function isEcho(heard: string, spoken: string): boolean {
  const words = plainWords(heard);
  return words.length > 0 && wordsInCommon(words, plainWords(spoken)) / words.length >= ECHO_SHARE;
}

export type Decision = "confirm" | "cancel";

const DECISIONS: ReadonlyMap<string, Decision> = new Map([
  ["conferma", "confirm"],
  ["annulla", "cancel"],
]);

/** Una decisione, solo se l'utente ha detto quella parola e nient'altro. */
export function decisionOf(heard: string): Decision | null {
  const words = plainWords(heard);
  return words.length === 1 ? (DECISIONS.get(words[0]) ?? null) : null;
}
