// Iniziali di un nome, al posto dell'icona di un progetto o di un gruppo che non ne ha una. Pura, testata con
// `node --test`.

/** Quante iniziali al massimo: ci stanno nel riquadro di 16px della favicon. */
export const MAX_INITIALS = 2;

/** Parole del nome: sequenze di lettere e cifre di qualsiasi alfabeto (trattini, punti e spazi le separano). */
const WORD = /[\p{L}\p{N}]+/gu;

/**
 * Le iniziali maiuscole delle prime `MAX_INITIALS` parole del nome ("sme-gecoexpo" → "SG", "lampo" → "L");
 * stringa vuota se il nome non ha lettere né cifre.
 */
export function initials(name: string): string {
  const words = name.normalize("NFC").match(WORD) ?? [];
  return words
    .slice(0, MAX_INITIALS)
    .map((word) => Array.from(word)[0].toLocaleUpperCase())
    .join("");
}
