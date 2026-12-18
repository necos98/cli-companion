import { useEffect, useState } from "react";

/** L'ora corrente (ms), aggiornata ogni `everyMs` finché `active`: per contatori e conti alla rovescia. */
export function useNow(active: boolean, everyMs: number): number {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    if (!active) return;
    const tick = () => setNow(Date.now());
    tick();
    const id = setInterval(tick, everyMs);
    return () => clearInterval(id);
  }, [active, everyMs]);
  return now;
}
