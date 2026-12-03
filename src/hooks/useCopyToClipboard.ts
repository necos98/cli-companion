import { useCallback, useEffect, useRef, useState } from "react";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import { report } from "../lib/errors";

/** Quanto resta il "Copiato" prima di tornare all'etichetta normale. */
const COPIED_MS = 1500;

/**
 * Copia un testo negli appunti. `copied` resta vero per un attimo dopo la copia, per dare un
 * riscontro; un errore si segnala all'utente (`scope` e' cio' che si stava copiando).
 */
export function useCopyToClipboard(scope: string): { copied: boolean; copy: (text: string) => void } {
  const [copied, setCopied] = useState(false);
  const timer = useRef<number | undefined>(undefined);

  useEffect(() => () => window.clearTimeout(timer.current), []);

  const copy = useCallback(
    (text: string) => {
      writeText(text).then(
        () => {
          setCopied(true);
          window.clearTimeout(timer.current);
          timer.current = window.setTimeout(() => setCopied(false), COPIED_MS);
        },
        (e: unknown) => report(scope, e, { notify: true }),
      );
    },
    [scope],
  );

  return { copied, copy };
}
