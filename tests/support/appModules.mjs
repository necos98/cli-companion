// Per importare i moduli di `src/app/` senza un bundler: i loro import relativi non hanno l'estensione, e le risorse
// (`?url`) esistono solo per Vite. Il backend è finto. Va chiamato prima di importarli, con `await import(...)`.

import { existsSync } from "node:fs";
import { registerHooks } from "node:module";
import { fileURLToPath } from "node:url";

const RESOURCE_RE = /\?url\b/;
const RELATIVE_WITHOUT_EXTENSION_RE = /^\.{1,2}\/(?:.*\/)?[^./]+$/;
const EMPTY_RESOURCE = 'data:text/javascript,export default "";';

function resolve(specifier, context, next) {
  if (RESOURCE_RE.test(specifier)) return { url: EMPTY_RESOURCE, shortCircuit: true };
  if (RELATIVE_WITHOUT_EXTENSION_RE.test(specifier) && context.parentURL) {
    const module = new URL(`${specifier}.ts`, context.parentURL);
    if (existsSync(fileURLToPath(module))) return next(module.href, context);
  }
  return next(specifier, context);
}

/** `invoke(comando, argomenti)` fa la parte del backend. */
export function useFakeBackend(invoke) {
  registerHooks({ resolve });
  globalThis.window = { __TAURI_INTERNALS__: { invoke: async (command, args) => invoke(command, args) } };
}
