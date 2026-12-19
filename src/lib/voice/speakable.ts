// Cosa si dice a voce di un testo scritto per essere letto: percorsi, codice, link e simboli non si leggono lettera
// per lettera. Il testo completo resta nel pannello. Puro.

const CODE_BLOCK = "Il codice è nel pannello.";
const LINK = "un link";
const FINGERPRINT = "un codice";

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

/** Codice in linea: un nome si legge, un'espressione no. */
function spokenCode(code: string): string {
  const name = code.trim();
  if (/[\\/]/.test(name)) return name;
  return /^[\p{L}\p{N}_.-]+(?:\(\))?$/u.test(name) ? words(name.replace(/\(\)$/, "")) : `${FINGERPRINT} nel pannello`;
}

/** Il testo da dire; vuoto se non c'è niente da dire. */
export function speakable(text: string): string {
  const spoken = text
    .replace(/(```|~~~)[\s\S]*?(?:\1|$)/g, ` ${CODE_BLOCK} `)
    .replace(/!?\[([^\]]*)\]\([^)]*\)/g, "$1")
    .replace(URL_RE, LINK)
    .replace(/`([^`\n]+)`/g, (_, code: string) => spokenCode(code))
    .replace(PATH_RE, spokenPath)
    .replace(HEX_RE, FINGERPRINT)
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
  return /[\p{L}\p{N}]/u.test(spoken) ? spoken : "";
}
