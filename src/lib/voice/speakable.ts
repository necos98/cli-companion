// Cosa si dice a voce di un testo scritto per essere letto: percorsi, codice, link e simboli non si leggono lettera
// per lettera. Il testo completo resta nel pannello. Puro.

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
const EMOJI_RE = /[\p{Extended_Pictographic}\u{FE0F}\u{200D}]/gu;

/** L'ultima parte di un percorso; "e/o", "24/7" e "1/2" non sono percorsi. */
function spokenPath(path: string): string {
  const absolute = /^(?:[A-Za-z]:|[\\/~.])/.test(path);
  const parts = path
    .replace(/(?::\d+){1,2}$/, "")
    .split(/[\\/]+/)
    .filter((part) => part !== "" && !/^(?:[A-Za-z]:|~|\.+)$/.test(part));
  const last = parts[parts.length - 1] ?? "";
  const plain = !absolute && parts.length === 2 && !/[._]/.test(path);
  // Il punto di fine frase resta al suo posto.
  const stop = /\.$/.test(path) ? "." : "";
  if (plain) return `${parts.join(" ")}${stop === "" || last.endsWith(".") ? "" : stop}`;
  return `${words(last.replace(/\.$/, ""))}${stop}`;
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
  const audible = (spoken: string): string => (AUDIBLE_RE.test(spoken) ? spoken : instead(spoken));

  const spoken = text
    .replace(/(```|~~~)[\s\S]*?(?:\1|$)/g, () => instead(` ${CODE_BLOCK} `))
    .replace(/!?\[([^\]]*)\]\(([^)]*)\)/g, (_, label: string, address: string) =>
      address.trim() === "" ? label : instead(label),
    )
    .replace(URL_RE, () => instead(LINK))
    .replace(/`([^`\n]+)`/g, (_, code: string) => audible(spokenCode(code) ?? instead(EXPRESSION)))
    .replace(PATH_RE, (path) => audible(spokenPath(path)))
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
