// L'elenco di ciò che la voce dice, o che le dà solo una pausa: ogni altro carattere conta come taciuto. Puro.
//
// Misurato in memoria con le voci italiane di Windows (Cosimo ed Elsa, `SpeechSynthesizer`): se la sintesi di una frase ha
// la stessa dimensione con e senza un carattere, quel carattere è muto. Un segno o una lettera entra qui solo se si sente
// con tutte e due. La punteggiatura non si legge, ma non cambia la richiesta.

/** Lettere latine: di quelle con un accento in un solo carattere le due voci ne saltano molte (`ø`, `đ`, `ā`, `š`, `ș`). */
const LETTERS = "A-Za-zÀ-ÏÑ-ÖÙ-Ýß-ïñ-öù-ýÿĄąĆ-ĉĘęĜĝĢ-ĥĴ-ķĹ-ļŁ-ņŒ-ŗŚ-şŢţŮůŴ-żǴǵǸǹȨȩḐḑḨḩḰḱḾḿṔṕẀ-ẃẐẑẗẘỲỳ";
/** Un accento scritto a parte: si dice almeno la lettera che lo porta. */
const ACCENTS = String.raw`\u0300-\u036F`;
const SIGNS = "+%&@$€£§°±×÷≠≤≥²½º";
const PUNCTUATION = String.raw`.,;:!?…'’‘‚"“”„«»‹›()\[\]{}\-–—_${"`"}•/`;
/** Le frecce che `toSpeech` cambia in una pausa. */
const ARROWS = "→⇒";
/** Segni con una regola loro: `#` (`silentSigns.ts`) si può tacere in un titolo e prima di un numero. */
const RULED_ELSEWHERE = "#";

const UNSAID_RE = new RegExp(
  [
    String.raw`[^\s${ACCENTS}0-9ª${LETTERS}${SIGNS}${PUNCTUATION}${ARROWS}${RULED_ELSEWHERE}]`,
    // Per JavaScript è uno spazio, ma non si vede.
    String.raw`\uFEFF`,
    // "1ª" si legge "prima"; senza una cifra prima, `ª` è muto.
    "(?<![0-9])ª",
    `(?<![${ACCENTS}${LETTERS}])[${ACCENTS}]`,
  ].join("|"),
  "u",
);

/**
 * Le emoji, con il colore della pelle, le bandiere e i numeri nel tasto: accanto a delle parole si possono tacere.
 * Le frecce come `↔` e `↗` lo sono solo se scritte come emoji: da sole sono segni, e mute.
 */
const EMOJI_RE =
  /(?![\u2190-\u21FF](?!\uFE0F))\p{Extended_Pictographic}\p{Emoji_Modifier}?|\p{Regional_Indicator}{2}|(?<=[0-9]\uFE0F?)\u20E3|[\uFE0F\u200D]/gu;

/** La voce dice ogni carattere del testo, già senza la formattazione; delle emoji non si tiene conto. */
export const saysEveryCharacter = (text: string): boolean => !UNSAID_RE.test(text.replace(EMOJI_RE, ""));
