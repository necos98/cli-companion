import { ignoreError } from "../lib/errors";
import { createFitBatch } from "../lib/fitBatch";

/** Il ridimensionamento di tutti i terminali montati, raggruppato (vedi `lib/fitBatch.ts`). */
export const fitBatch = createFitBatch({
  frame: (run) => void requestAnimationFrame(run),
  wait: (run, ms) => void setTimeout(run, ms),
  now: () => performance.now(),
  onError: ignoreError("ridimensionamento di un terminale che si sta smontando"),
});
