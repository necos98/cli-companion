// Percorsi della tab File: quello assoluto nativo da copiare e le briciole del percorso relativo.
// Funzioni pure a zero dipendenze (solo i tipi dei bindings), importabili sia dall'app sia dai
// test `node --test`.

import type { TargetKind } from "../bindings/TargetKind.ts";

/** Una radice con lettera di unita' (`C:\`) o UNC (`\\server`) e' un path Windows. */
const WINDOWS_STYLE_ROOT = /^([A-Za-z]:|\\\\)/;

/** Il target locale non ha un separatore fisso: `\` su Windows, `/` su Linux (path POSIX). */
function separatorOf(kind: TargetKind, rootPath: string): string {
  return kind === "windows" && WINDOWS_STYLE_ROOT.test(rootPath) ? "\\" : "/";
}

const TRAILING_SEPARATORS = /[\\/]+$/;
const CURRENT_DIR_PREFIX = /^(\.\/)+/;

/**
 * Percorso assoluto nativo di `rel` (relativo a `rootPath`, con `/`): nei workspace Windows i
 * separatori sono `\` (su Linux `/`), in quelli WSL `/`, cosi' il percorso incollato funziona nel terminale
 * del workspace. `rel` vuoto o `.` e' la radice stessa.
 */
export function joinNativePath(kind: TargetKind, rootPath: string, rel: string): string {
  const sep = separatorOf(kind, rootPath);
  const clean = rel.replace(CURRENT_DIR_PREFIX, "");
  if (clean === "" || clean === ".") return rootPath;
  // Una radice come `C:\` o `/` perde il separatore finale ma lo ritrova nell'unione.
  const base = rootPath.replace(TRAILING_SEPARATORS, "");
  return `${base}${sep}${clean.split("/").join(sep)}`;
}

export interface Crumb {
  name: string;
  /** Percorso relativo fino a questo segmento incluso. */
  path: string;
}

/** I segmenti di un percorso relativo, ciascuno col percorso cumulativo; l'ultimo e' il file. */
export function breadcrumbSegments(relPath: string): Crumb[] {
  const crumbs: Crumb[] = [];
  let path = "";
  for (const name of relPath.split("/")) {
    if (name === "") continue;
    path = path === "" ? name : `${path}/${name}`;
    crumbs.push({ name, path });
  }
  return crumbs;
}
