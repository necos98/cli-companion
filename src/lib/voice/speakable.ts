// Cosa si dice a voce di un testo scritto per essere letto: percorsi, codice, link e simboli non si leggono lettera
// per lettera. Il testo completo resta nel pannello. Puro.

import { hasTwoDots, namesCurrentFolder } from "./dotFolders.ts";
import { withoutFormatting } from "./formatting.ts";
import { saysEveryCharacter } from "./sayable.ts";
import { hasSilentSign } from "./silentSigns.ts";
import { emphasisUnderscores, isAbsolute, spokenGroup, spokenPair } from "./slashGroups.ts";

const CODE_BLOCK = "Il codice è nel pannello.";
const LINK = "un link";
const FINGERPRINT = "un codice";
const EXPRESSION = "un codice nel pannello";

/** C'è almeno una parola o un numero da dire. */
const AUDIBLE_RE = /[\p{L}\p{N}]/u;

/** Un identificativo o un hash: nessuno lo scrive ascoltandolo. */
const HEX_RE = /\b(?=[0-9a-f-]*\d)(?=[0-9a-f-]*[a-f])[0-9a-f]{7,}(?:-[0-9a-f]{4,})*\b/gi;
const URL_RE = /\b(?:https?:\/\/|www\.)[^\s<>"'`)\]]+/gi;
/** `C:\a\b`, `/a/b`, `./a`, `~/a`, `a/b/c.ts` (con riga e colonna, se ci sono). */
const PATH_RE =
  /(?<![\p{L}\p{N}_])(?:[A-Za-z]:[\\/]|\\\\|~[\\/]|\.{1,2}[\\/]|\/)?(?:[\p{L}\p{N}_.@-]+[\\/])+[\p{L}\p{N}_.@-]*(?::\d+){0,2}/gu;
/** Codice in linea che è un solo percorso, e non un comando che ne contiene. */
const ONLY_PATH_RE = /^(?:[A-Za-z]:|~)?[\p{L}\p{N}_.@\\/-]+(?::\d+){0,2}$/u;
/** Ciò che può stare attaccato prima di un percorso; altro (`host:`, `$HOME`) ne è una parte che non si dice. */
const BEFORE_PATH_RE = /^[\s([{"'«“‘`,*_~|>→⇒—–]?$/;
/** La prima parte di un percorso relativo che può essere un sito: `esempio.it`, `10.0.0.1`. */
const HOST_RE = /[^.]\.\p{L}[\p{L}\p{N}-]+\.?$|^(?:\d{1,3}\.){3}\d{1,3}$/u;
/** La prima parte di un percorso relativo che è di certo un indirizzo: `utente@host`, ma non `@scope`. */
const USER_AT_HOST_RE = /.@/;
/** La prima parte che non si può tacere: il computer stesso, o un'opzione attaccata al percorso (`-I/usr/lib`). */
const LOCALHOST_OR_OPTION_RE = /^(?:localhost\.?$|-)/i;
const SCHEME = "://";
/** Segni che in un percorso vero si possono tacere: se ne dice la fine. */
const PATH_SIGNS_RE = /[\\~]/g;
/** Codice in linea che comincia come un numero negativo: `-1`, `-.5`, `-10px`. Il segno non si dice. */
const NEGATIVE_NUMBER_RE = /^-\.?\p{N}/u;
/** Le lettere attaccate al numero dopo i due punti: il `ab` di `a/b:3ab`. */
const GLUED_RE = /^\w*/;
const EMOJI_RE = /[\p{Extended_Pictographic}\u{FE0F}\u{200D}]/gu;

/** I trattini bassi attorno a un nome: in Markdown sono un grassetto o un corsivo, e a voce non si dicono. */
const OUTER_UNDERSCORES_RE = /^_+|(?<!_)_+$/g;

const withoutOuterUnderscores = (name: string): string => name.replace(OUTER_UNDERSCORES_RE, "");
const withoutPosition = (path: string): string => path.replace(/(?::\d+){1,2}$/, "");

/** Le parti di un percorso che hanno un nome. */
const namedParts = (path: string): string[] =>
  withoutPosition(path)
    .split(/[\\/]+/)
    .filter((part) => part !== "" && !/^(?:[A-Za-z]:|~|\.+)$/.test(part));

/** L'ultima parte di un percorso. */
function spokenEnd(path: string): string {
  const last = namedParts(path).pop() ?? "";
  // Il punto di fine frase resta al suo posto.
  const stop = /\.$/.test(path) ? "." : "";
  return `${words(last.replace(/\.$/, ""))}${stop}`;
}

/**
 * La prima parte di `path`, così com'è scritta, dice che è un indirizzo o un'opzione, e non se ne sente la fine. `after`
 * lo segue.
 */
function startsElsewhere(path: string, first: string, after: string): boolean {
  if (USER_AT_HOST_RE.test(first) || (!isAbsolute(path) && HOST_RE.test(first))) return true;
  // Con un punto, anche solo in fondo, `localhost/a.` e `localhost/a:80.` possono essere indirizzi: nel dubbio lo sono.
  const dotted = path.includes(".") || after.startsWith(".");
  return LOCALHOST_OR_OPTION_RE.test(first) && (dotted || spokenPair(path) === null);
}

/**
 * È un percorso vero, e se ne dice la fine: non un indirizzo, e non uno che risale (`a/..`). `before` lo precede,
 * `after` lo segue.
 */
function saysPath(path: string, before: string, after: string): boolean {
  if (!BEFORE_PATH_RE.test(before) || path.startsWith("\\\\")) return false;
  const parts = withoutPosition(path).split(/[\\/]+/);
  const first = parts[0] ?? "";
  // Un trattino basso può essere del nome o di un corsivo: basta che una delle due letture sia un indirizzo.
  if ([first, withoutOuterUnderscores(first)].some((name) => startsElsewhere(path, name, after))) return false;
  const end = parts.filter((part) => part !== "").pop() ?? "";
  return !/^\.{2,}$/.test(withoutOuterUnderscores(end));
}

/** Il percorso senza i `..` fra due cartelle con un nome (`a/../b`): se ne dice la fine, che non cambia. */
function withoutInnerClimbs(path: string): string {
  const parts = path.split(/[\\/]+/);
  const named = parts.map((part) => AUDIBLE_RE.test(part) && !/^[A-Za-z]:$/.test(part));
  const first = named.indexOf(true);
  const last = named.lastIndexOf(true);
  return parts.filter((part, index) => part !== ".." || index < first || index > last).join("/");
}

/** Due punti di fila che non si dicono, fuori dai percorsi che risalgono solo nel mezzo. */
const hasSilentDots = (text: string): boolean => hasTwoDots(text.replace(PATH_RE, withoutInnerClimbs));

/** Oltre alla formattazione ci sono caratteri, segni o punti che non si dicono. */
function hasSilentParts(prose: string): boolean {
  const content = withoutFormatting(prose);
  return (
    !saysEveryCharacter(content.replace(PATH_RE, (path) => path.replace(PATH_SIGNS_RE, " "))) ||
    namesCurrentFolder(content) ||
    hasSilentSign(prose) ||
    // Anche prima di togliere la formattazione: in `**main..**.` il punto finale ne farebbe dei puntini.
    [prose, content].some(hasSilentDots)
  );
}

/** Un nome scritto da programmatori, a parole: `open_turn` → "open turn". */
function words(name: string): string {
  return name
    .replace(/[_-]+/g, " ")
    .replace(/(\p{Ll})(\p{Lu})/gu, "$1 $2")
    .trim();
}

/** Codice in linea: un nome si legge, un'espressione (`null`) no. */
function spokenCode(code: string): string | null {
  const name = code.trim();
  if (/[\\/]/.test(name)) return name;
  return /^[\p{L}\p{N}_.-]+(?:\(\))?$/u.test(name) ? words(name.replace(/\(\)$/, "")) : null;
}

/**
 * Il codice in linea è un solo nome o un solo percorso: un comando con dei percorsi ne perde dei pezzi, un numero
 * negativo il segno, e `main..` i punti (guardati qui: dopo, un punto di fine frase ne farebbe dei puntini).
 */
function saysCode(code: string): boolean {
  const name = code.trim();
  if (hasSilentDots(name)) return false;
  return /[\\/]/.test(name) ? ONLY_PATH_RE.test(name) : !NEGATIVE_NUMBER_RE.test(withoutOuterUnderscores(name));
}

export interface Speech {
  /** Il testo da dire; vuoto se non c'è niente da dire. */
  text: string;
  /** Dice tutto ciò che è scritto: cambia al più la forma, nulla è taciuto o sostituito da una parola generica. */
  whole: boolean;
}

/** Il testo da dire, e se dice tutto. */
export function toSpeech(text: string): Speech {
  let whole = true;
  /** Ciò che si dice al posto di qualcosa che resta solo scritto. */
  const instead = (spoken: string): string => {
    whole = false;
    return spoken;
  };
  const say = (spoken: string, complete: boolean): string =>
    complete && AUDIBLE_RE.test(spoken) ? spoken : instead(spoken);

  const prose = text
    .replace(/(```|~~~)[\s\S]*?(?:\1|$)/g, () => instead(` ${CODE_BLOCK} `))
    .replace(/!?\[([^\]]*)\]\(([^)]*)\)/g, (_, label: string, address: string) =>
      address.trim() === "" ? label : instead(label),
    )
    .replace(URL_RE, () => instead(LINK))
    .replace(/`([^`\n]+)`/g, (_, code: string) => say(spokenCode(code) ?? instead(EXPRESSION), saysCode(code)));
  if (prose.includes(SCHEME) || hasSilentParts(prose)) whole = false;

  const emphasis = emphasisUnderscores(prose);
  const spoken = prose
    .replace(PATH_RE, (path, offset: number) => {
      const end = spokenEnd(path);
      const after = prose.slice(offset + path.length);
      // Un indirizzo, o un percorso che finisce con dei soli segni: al più è una coppia, ma qualcosa non si sente.
      if (!saysPath(path, prose.charAt(offset - 1), after) || !AUDIBLE_RE.test(end)) {
        return instead(spokenPair(path) ?? end);
      }
      const group = spokenGroup(path, (index) => emphasis.has(offset + index));
      if (group === null) return end;
      // Un identificativo attaccato a un nome (`xaBcdef12`) si riconosce solo con le parole staccate, come in `end`; uno
      // interrotto dai due punti (`bcde1:3ab`) solo senza il numero che li segue.
      const names = [end, `${end}${GLUED_RE.exec(after)?.[0] ?? ""}`];
      return names.some((name) => name.search(HEX_RE) !== -1) ? instead(group) : group;
    })
    .replace(HEX_RE, () => instead(FINGERPRINT))
    .replace(EMOJI_RE, "")
    // Righe di tabella: le celle si separano con una pausa, la riga dei trattini non si legge.
    .replace(/^[\s|:-]*-{2,}[\s|:-]*$/gm, "")
    .replace(/\s*\|\s*/g, ", ")
    // Titoli, citazioni, elenchi, grassetti.
    .replace(/^\s*(?:#{1,6}|>|[-*+•])\s+/gm, "")
    .replace(/[*_~`#<>{}[\]\\^=]+/g, " ")
    .replace(/\s*(?:→|->|⇒)\s*/g, ", ")
    .replace(/\s*[—–]\s*/g, ", ")
    .replace(/\s+/g, " ")
    .replace(/\s+([,.;:!?])/g, "$1")
    .replace(/^(?:[,.;:]\s*)+/, "")
    .replace(/(?:,\s*){2,}/g, ", ")
    .trim();
  if (AUDIBLE_RE.test(spoken)) return { text: spoken, whole };
  return { text: "", whole: text.trim() === "" };
}

/** Il testo da dire, quando non serve sapere se dice tutto. */
export const speakable = (text: string): string => toSpeech(text).text;
