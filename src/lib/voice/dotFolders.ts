// La cartella corrente e quella superiore scritte da sole, `.` e `..`: la voce non le pronuncia, e senza si sente un'altra
// richiesta. Un punto di fine frase e i puntini di sospensione non lo sono; nel dubbio sì. Puro.

/** Dopo il nome: non continua in un altro nome (`.env`), in un percorso (`./a`) o in puntini di sospensione. */
const NAME_END = String.raw`(?![\p{L}\p{N}.…\\/])`;

/** Segni uguali in apertura e in chiusura: da soli non dicono se il punto che segue è fuori o dentro. */
const PAIRED_MARK = "[\"'’`*_~]";

/** `..` non attaccato a una parola: nessuna frase finisce con due punti fermi. */
const PARENT_RE = new RegExp(String.raw`(?<![.…]|[\p{L}\p{N}]\p{M}*)\.\.${NAME_END}`, "u");

/** `.` dopo uno spazio, un'apertura o una pausa; dopo una parola, una chiusura o un'emoji è la fine della frase. */
const CURRENT_RE = new RegExp(String.raw`(?<=(?:^|[\s\p{Cf}([{«“‘„<|,;:—–-])${PAIRED_MARK}*)\.${NAME_END}`, "u");

/** `.` chiuso fra due segni uguali, anche se attaccati a una parola: `cartella"."`. */
const ENCLOSED_CURRENT_RE = new RegExp(String.raw`(${PAIRED_MARK})\.\1`, "u");

/** Il testo, senza la formattazione, nomina la cartella corrente o quella superiore con i soli punti. */
export const namesDotFolder = (text: string): boolean =>
  PARENT_RE.test(text) || CURRENT_RE.test(text) || ENCLOSED_CURRENT_RE.test(text);
