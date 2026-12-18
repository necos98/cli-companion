import { X } from "lucide-react";
import { cancelDictation } from "../../app/actions/dictation";
import { useNow } from "../../hooks/useNow";
import { useStore } from "../../hooks/useStore";
import { MAX_DICTATION_SECONDS, formatClock } from "../../lib/dictation";
import { dictationStore } from "../../stores/dictation";
import { Button } from "../ui/button";

/** Ogni quanto si aggiorna il tempo della registrazione. */
const CLOCK_TICK_MS = 250;

const PHASE_TEXTS = {
  requesting: "Consenti l'uso del microfono…",
  recording: "In ascolto",
  transcribing: "Trascrizione su questo PC…",
} as const;

function RecordingClock({ since }: { since: number }) {
  const now = useNow(true, CLOCK_TICK_MS);
  return (
    <span role="timer" className="font-mono tabular-nums">
      {formatClock((now - since) / 1000)} / {formatClock(MAX_DICTATION_SECONDS)}
    </span>
  );
}

/** Sotto il campo del composer: cosa sta facendo la dettatura del tab, o perché non ha dato testo. */
export default function DictationStatusLine({ tabId }: { tabId: string }) {
  const phase = useStore(dictationStore, (s) => s.phase);
  const problem = useStore(dictationStore, (s) => (s.problem?.tabId === tabId ? s.problem.message : null));

  if (phase.kind !== "idle" && phase.tabId === tabId) {
    return (
      <div className="flex flex-wrap items-center gap-2 px-1 text-[12px] text-text-secondary">
        {phase.kind === "recording" && (
          <span
            aria-hidden="true"
            className="h-2 w-2 flex-none rounded-full bg-destructive motion-safe:animate-pulse"
          />
        )}
        <span role="status">{PHASE_TEXTS[phase.kind]}</span>
        {phase.kind === "recording" && <RecordingClock since={phase.since} />}
        <Button variant="ghost" size="sm" className="ml-auto h-6 px-2" onClick={cancelDictation}>
          Annulla
          <kbd className="font-mono text-[11px] text-faint">Esc</kbd>
        </Button>
      </div>
    );
  }
  if (problem === null) return null;
  return (
    <div className="flex items-start gap-2 px-1 text-[12px]">
      <p role="alert" className="min-w-0 flex-1 break-words text-destructive">
        {problem}
      </p>
      <button
        type="button"
        aria-label="Chiudi il messaggio della dettatura"
        onClick={() => dictationStore.problemDismissed(tabId)}
        className="flex-none rounded text-text-secondary hover:text-foreground focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring"
      >
        <X className="h-3.5 w-3.5" aria-hidden="true" />
      </button>
    </div>
  );
}
