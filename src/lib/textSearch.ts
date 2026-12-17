// Ricerca testuale condivisa (palette dei comandi, ricerca dei workspace): parole cercate e confronto senza
// badare a maiuscole e accenti. Pura, testata con `node --test`.

/** Minuscole e senza accenti (é → e), per confrontare testi scritti in modi diversi. */
export function normalizeSearch(text: string): string {
  return text
    .toLowerCase()
    .normalize("NFD")
    .replace(/[\u0300-\u036f]/g, "");
}

/** Parole del testo cercato, già normalizzate; nessuna se è vuoto o solo spazi. */
export function searchWords(query: string): string[] {
  return normalizeSearch(query).split(/\s+/).filter(Boolean);
}

/** Vero se ogni parola compare nel testo (in qualsiasi ordine); nessuna parola = tutto corrisponde. */
export function matchesWords(text: string, words: readonly string[]): boolean {
  const haystack = normalizeSearch(text);
  return words.every((w) => haystack.includes(w));
}
