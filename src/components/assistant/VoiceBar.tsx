import { Mic, MicOff, Pencil, Square } from "lucide-react";
import {
  correctHeard,
  interruptVoice,
  pressVoice,
  releaseVoice,
  resumeListening,
  startVoice,
  stopVoice,
} from "../../app/actions/voice";
import { useStore } from "../../hooks/useStore";
import { PHASE_LABELS } from "../../lib/voice/texts";
import { voiceStore } from "../../stores/voice";
import { Button } from "../ui/button";
import VoiceLevel from "./VoiceLevel";

/** Tenendo premuto per parlare: il pulsante ascolta finché non lo si rilascia, anche con Spazio o Invio. */
function HoldButton() {
  return (
    <Button
      size="sm"
      className="touch-none"
      onPointerDown={(e) => {
        e.currentTarget.setPointerCapture(e.pointerId);
        pressVoice();
      }}
      onPointerUp={releaseVoice}
      onPointerCancel={releaseVoice}
      onKeyDown={(e) => {
        if (e.key !== " " && e.key !== "Enter") return;
        e.preventDefault();
        if (!e.repeat) pressVoice();
      }}
      onKeyUp={(e) => {
        if (e.key === " " || e.key === "Enter") releaseVoice();
      }}
      onBlur={releaseVoice}
    >
      <Mic aria-hidden="true" />
      Tieni premuto e parla
    </Button>
  );
}

/** La conversazione a voce nel pannello: avviarla, vedere a che punto è, correggere ciò che ha capito, spegnerla. */
export default function VoiceBar() {
  const phase = useStore(voiceStore, (s) => s.phase);
  const heard = useStore(voiceStore, (s) => s.heard);
  const notice = useStore(voiceStore, (s) => s.notice);
  const hold = useStore(voiceStore, (s) => s.status?.settings.mode === "hold");
  const shortcut = useStore(voiceStore, (s) => s.status?.shortcut);

  if (phase === "off") {
    return (
      <div className="flex flex-none items-center gap-2 px-4 pb-2 text-[12px] text-faint">
        <Button size="sm" variant="outline" title={shortcut} onClick={() => void startVoice()}>
          <Mic aria-hidden="true" />
          Parla
        </Button>
        {PHASE_LABELS.off}
      </div>
    );
  }
  return (
    <section
      aria-label="Conversazione a voce"
      className="mx-3 mb-2 flex flex-none flex-col gap-2 rounded-xl border border-border-strong bg-surface px-3 py-2 text-[12.5px]"
    >
      <div className="flex items-center gap-2">
        <VoiceLevel />
        {/* Non è un annuncio: un lettore di schermo parlerebbe sopra la voce. */}
        <span className="min-w-0 flex-1 truncate">{PHASE_LABELS[phase]}</span>
        {(phase === "speaking" || phase === "thinking") && (
          <Button size="sm" variant="ghost" onClick={interruptVoice}>
            <Square aria-hidden="true" />
            Ferma
          </Button>
        )}
        {phase === "correcting" && (
          <Button size="sm" variant="ghost" onClick={resumeListening}>
            <Mic aria-hidden="true" />
            Torna ad ascoltare
          </Button>
        )}
        <Button size="sm" variant="outline" title={hold ? undefined : shortcut} onClick={stopVoice}>
          <MicOff aria-hidden="true" />
          Spegni
        </Button>
      </div>
      {hold && phase !== "starting" && phase !== "correcting" && <HoldButton />}
      {heard !== null && phase !== "correcting" && (
        <div className="flex items-start gap-2 text-text-secondary">
          <p className="min-w-0 flex-1 break-words">Ho capito: «{heard}»</p>
          <Button size="sm" variant="ghost" onClick={correctHeard}>
            <Pencil aria-hidden="true" />
            Correggi
          </Button>
        </div>
      )}
      {notice && <p className="break-words text-status-attention">{notice}</p>}
    </section>
  );
}
