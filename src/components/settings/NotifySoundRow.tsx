import { useEffect, useRef, useState } from "react";
import type { ChangeEvent } from "react";
import { Check, Loader2, Mic, Play, RotateCcw, Square, Upload, X } from "lucide-react";
import type { NotifySoundKind } from "../../lib/tauri";
import {
  chooseSoundFile,
  confirmDraft,
  discardDraft,
  listenSound,
  previewDraft,
  resetSound,
} from "../../app/actions/notifySounds";
import { startRecording, stopRecording } from "../../app/actions/soundRecording";
import { SOUND_FILE_ACCEPT, formatSeconds, recordingSecondsLeft } from "../../lib/soundClip";
import { useStore } from "../../hooks/useStore";
import { isRecording, notifySoundsStore } from "../../stores/notifySounds";
import { Button } from "../ui/button";
import { Pill, SettingRow } from "./shared";

/** Ogni quanto si aggiorna il conto alla rovescia della registrazione. */
const COUNTDOWN_TICK_MS = 200;

const TEXTS: Record<NotifySoundKind, { title: string; help: string }> = {
  ding: { title: "Fine lavoro", help: "Quando un agente ha finito. Lo suona anche la prova delle notifiche." },
  attention: { title: "Serve una risposta", help: "Quando un agente aspetta una tua risposta." },
  completion: { title: "Completamento", help: "Per gruppi di task, obiettivi e milestone." },
};

/** L'ora corrente, aggiornata finché `active`: serve al conto alla rovescia. */
function useNow(active: boolean): number {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    if (!active) return;
    const tick = () => setNow(Date.now());
    tick();
    const id = setInterval(tick, COUNTDOWN_TICK_MS);
    return () => clearInterval(id);
  }, [active]);
  return now;
}

/**
 * Un suono di notifica: ascolto, file (si usa subito), registrazione (si ascolta e poi si conferma) e ripristino.
 * L'esito dei salvataggi va nella conferma unica in cima alla pagina; qui restano i motivi per cui un file o una
 * registrazione non vanno bene.
 */
export default function NotifySoundRow({ kind }: { kind: NotifySoundKind }) {
  const slot = useStore(notifySoundsStore, (s) => s.slots[kind]);
  const custom = useStore(notifySoundsStore, (s) => s.sounds[kind]);
  const someoneRecording = useStore(notifySoundsStore, isRecording);
  const fileInput = useRef<HTMLInputElement>(null);
  const recording = slot.recordingSince !== null;
  const now = useNow(recording);
  const texts = TEXTS[kind];
  const errorId = `notify-sound-${kind}-error`;
  const locked = slot.busy || (someoneRecording && !recording);

  const onFile = (e: ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    // Svuota la scelta: lo stesso file si può riscegliere dopo un errore.
    e.target.value = "";
    if (file) void chooseSoundFile(kind, file);
  };

  return (
    <SettingRow
      stack
      title={
        <span className="flex items-center gap-2">
          {texts.title}
          <Pill tone={custom ? "ok" : undefined}>
            {custom ? `Personalizzato · ${formatSeconds(custom.duration_ms / 1000)}` : "Predefinito"}
          </Pill>
        </span>
      }
      help={texts.help}
    >
      <div
        role="group"
        aria-label={texts.title}
        aria-describedby={slot.error ? errorId : undefined}
        className="flex flex-wrap items-center gap-2"
      >
        <Button size="sm" variant="outline" onClick={() => listenSound(kind)}>
          <Play />
          Ascolta
        </Button>
        <Button size="sm" variant="outline" disabled={locked || recording} onClick={() => fileInput.current?.click()}>
          <Upload />
          Scegli un file…
        </Button>
        <input
          ref={fileInput}
          type="file"
          accept={SOUND_FILE_ACCEPT}
          className="hidden"
          tabIndex={-1}
          aria-hidden="true"
          onChange={onFile}
        />
        {recording ? (
          <Button size="sm" variant="destructive" onClick={stopRecording}>
            <Square />
            Ferma ({recordingSecondsLeft(slot.recordingSince ?? now, now)} s)
          </Button>
        ) : (
          <Button size="sm" variant="outline" disabled={locked} onClick={() => void startRecording(kind)}>
            <Mic />
            Registra
          </Button>
        )}
        <Button
          size="sm"
          variant="ghost"
          disabled={locked || recording || !custom}
          onClick={() => void resetSound(kind)}
        >
          <RotateCcw />
          Ripristina predefinito
        </Button>
        {slot.busy && <Loader2 className="h-4 w-4 animate-spin" aria-label="Operazione in corso" />}
      </div>

      {slot.draft && (
        <div className="flex flex-wrap items-center gap-2 rounded-md border bg-muted/40 p-2">
          <span className="text-[12px]">Registrazione · {formatSeconds(slot.draft.durationMs / 1000)}</span>
          <Button size="sm" variant="outline" onClick={() => void previewDraft(kind)}>
            <Play />
            Ascolta
          </Button>
          <Button size="sm" disabled={locked || recording} onClick={() => void confirmDraft(kind)}>
            <Check />
            Usa questa registrazione
          </Button>
          <Button size="sm" variant="ghost" disabled={slot.busy} onClick={() => discardDraft(kind)}>
            <X />
            Scarta
          </Button>
        </div>
      )}

      {slot.error && (
        <p id={errorId} role="alert" className="whitespace-pre-wrap text-xs text-destructive">
          {slot.error}
        </p>
      )}
    </SettingRow>
  );
}
