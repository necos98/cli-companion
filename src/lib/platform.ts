// Sistema operativo dell'host. Il target locale dell'app (`kind: "windows"` nei dati e nei
// binding) su Linux è la macchina stessa: stessa chiave, etichette e campi diversi.
// Lo si ricava dallo user agent: su Windows (WebView2) non contiene mai "Linux".

export const IS_LINUX = typeof navigator !== "undefined" && /Linux/i.test(navigator.userAgent);

/** Nome dell'ambiente locale mostrato nell'interfaccia. */
export const LOCAL_ENV_LABEL = IS_LINUX ? "Linux" : "Windows";

/** Sigla dell'ambiente locale nei badge (`WIN` / `LNX`). */
export const LOCAL_ENV_BADGE = IS_LINUX ? "LNX" : "WIN";
