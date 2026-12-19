import { MicOff } from "lucide-react";
import { stopVoice } from "../../app/actions/voice";
import { useStore } from "../../hooks/useStore";
import { PHASE_LABELS } from "../../lib/voice/texts";
import { voiceStore } from "../../stores/voice";
import VoiceLevel from "./VoiceLevel";

/** Nella barra del titolo, anche con il pannello chiuso: il microfono è acceso, cosa fa, e il clic che lo spegne. */
export default function VoiceIndicator() {
  const phase = useStore(voiceStore, (s) => s.phase);
  if (phase === "off") return null;
  return (
    <button
      type="button"
      aria-label={`Spegni il microfono (${PHASE_LABELS[phase]})`}
      title="Spegni il microfono"
      onClick={stopVoice}
      className="flex h-7 flex-shrink-0 items-center gap-2 rounded-[7px] border border-border-strong px-2 text-[12.5px] text-foreground transition-colors hover:bg-surface focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring"
    >
      <VoiceLevel />
      {PHASE_LABELS[phase]}
      <MicOff className="h-3.5 w-3.5 text-destructive" aria-hidden="true" />
    </button>
  );
}
