import { useEffect, useState } from "react";
import { errorMessage, report } from "../../lib/errors";

export type Loaded<T> = { status: "loading" } | { status: "error"; message: string } | { status: "ready"; data: T };

/**
 * Carica un dato asincrono: di nuovo ogni volta che cambia `load` (da memoizzare con
 * `useCallback`, o cambiera' a ogni render). Una risposta arrivata dopo il cambio, o dopo lo
 * smontaggio, si scarta. `scope` dice nel log cosa si stava leggendo.
 */
export function useLoaded<T>(scope: string, load: () => Promise<T>): Loaded<T> {
  const [state, setState] = useState<Loaded<T>>({ status: "loading" });

  useEffect(() => {
    let current = true;
    setState({ status: "loading" });
    load().then(
      (data) => {
        if (current) setState({ status: "ready", data });
      },
      (e: unknown) => {
        if (!current) return;
        report(scope, e);
        setState({ status: "error", message: errorMessage(e) });
      },
    );
    return () => {
      current = false;
    };
  }, [scope, load]);

  return state;
}
