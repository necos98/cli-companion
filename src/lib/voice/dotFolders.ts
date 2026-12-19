// I punti che la voce non pronuncia e senza i quali si sente un'altra richiesta: la cartella corrente scritta da sola,
// `.`, e due punti di fila, da soli (`..`) o attaccati a un nome (`main..feature`). Un punto di fine frase e i puntini di
// sospensione non lo sono; nel dubbio sì. Puro.

/** Dopo il nome: non continua in un altro nome (`.env`), in un percorso (`./a`) o in puntini di sospensione. */
const NAME_END = String.raw`(?![\p{L}\p{N}.…\\/])`;

/** Segni uguali in apertura e in chiusura: da soli non dicono se il punto che segue è fuori o dentro. */
const PAIRED_MARK = "[\"'’`*_~]";

/** Due punti esatti: nessuna frase finisce così, e da tre in su sono puntini di sospensione. */
const TWO_DOTS_RE = /(?<!\.)\.\.(?!\.)/;

/** `.` dopo uno spazio, un'apertura o una pausa; dopo una parola, una chiusura o un'emoji è la fine della frase. */
const CURRENT_RE = new RegExp(String.raw`(?<=(?:^|[\s\p{Cf}([{«“‘„<|,;:—–-])${PAIRED_MARK}*)\.${NAME_END}`, "u");

/** `.` chiuso fra due segni uguali, anche se attaccati a una parola: `cartella"."`. */
const ENCLOSED_CURRENT_RE = new RegExp(String.raw`(${PAIRED_MARK})\.\1`, "u");

/** Il testo ha due punti di fila: la cartella superiore, o un intervallo di git. */
export const hasTwoDots = (text: string): boolean => TWO_DOTS_RE.test(text);

/** Il testo, senza la formattazione, nomina la cartella corrente con il solo punto. */
export const namesCurrentFolder = (text: string): boolean => CURRENT_RE.test(text) || ENCLOSED_CURRENT_RE.test(text);
