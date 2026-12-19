import { useEffect } from "react";
import { Download, Play, Trash2 } from "lucide-react";
import { refreshVoiceStatus } from "../../app/actions/voice";
import { changeVoiceSettings, openVoiceInstall, previewVoice, removeVoice } from "../../app/actions/voiceSetup";
import { formatSize } from "../../lib/chatAttachments";
import { NO_VOICE, VOICE_MODES, voiceDownloadBytes, voiceInstalled } from "../../lib/voiceStatus";
import { useStore } from "../../hooks/useStore";
import type { VoiceMode } from "../../bindings/VoiceMode";
import type { VoiceStatus } from "../../bindings/VoiceStatus";
import { voiceStore } from "../../stores/voice";
import { Button } from "../ui/button";
import { Switch } from "../ui/switch";
import { SettingRow, SettingsGroup, rowSelectClass } from "./shared";

const MODES = Object.keys(VOICE_MODES) as VoiceMode[];
/** Silenzi e velocità proposti, entro i limiti del backend (`voice/settings.rs`). */
const PAUSES = [
  { ms: 500, label: "Mezzo secondo" },
  { ms: 700, label: "0,7 secondi" },
  { ms: 850, label: "0,85 secondi" },
  { ms: 1000, label: "Un secondo" },
];
const RATES = [80, 90, 100, 115, 130, 150, 175];

/** Le scelte proposte, più quella in uso se viene da un altro PC. */
const withCurrent = (values: readonly number[], current: number): number[] =>
  values.includes(current) ? [...values] : [...values, current].sort((a, b) => a - b);

const pauseLabel = (ms: number): string => PAUSES.find((p) => p.ms === ms)?.label ?? `${ms} millisecondi`;

function ListeningRows({ status }: { status: VoiceStatus }) {
  const { settings } = status;
  const dialogue = settings.mode === "dialogue";
  return (
    <>
      <SettingRow title="Come si parla" help={VOICE_MODES[settings.mode].help}>
        <select
          aria-label="Come si parla con l'assistente"
          value={settings.mode}
          onChange={(e) => void changeVoiceSettings({ mode: e.target.value as VoiceMode })}
          className={rowSelectClass}
        >
          {MODES.map((mode) => (
            <option key={mode} value={mode}>
              {VOICE_MODES[mode].label}
            </option>
          ))}
        </select>
      </SettingRow>
      {dialogue && (
        <>
          <SettingRow
            title="Silenzio che chiude la frase"
            help="Più è lungo, meno rischi di essere interrotto in una pausa; più è breve, prima risponde."
          >
            <select
              aria-label="Silenzio che chiude la frase"
              value={settings.pause_ms}
              onChange={(e) => void changeVoiceSettings({ pause_ms: Number(e.target.value) })}
              className={rowSelectClass}
            >
              {withCurrent(
                PAUSES.map((p) => p.ms),
                settings.pause_ms,
              ).map((ms) => (
                <option key={ms} value={ms}>
                  {pauseLabel(ms)}
                </option>
              ))}
            </select>
          </SettingRow>
          <SettingRow
            title="Interrompi parlando"
            help="Parlando sopra la risposta, l'assistente si ferma. Se con le casse si sente da solo, spegnilo: ti ascolta quando ha finito di parlare."
          >
            <Switch
              checked={settings.interrupt}
              onCheckedChange={(interrupt) => void changeVoiceSettings({ interrupt })}
              label="Interrompi parlando"
            />
          </SettingRow>
        </>
      )}
      <SettingRow
        title="Scorciatoia anche in secondo piano"
        help={
          <>
            {status.shortcut} funziona sempre dentro l'app. Accendendola vale anche mentre usi un altro programma.
            {status.shortcut_problem && (
              <span role="alert" className="mt-1 block text-status-attention">
                {status.shortcut_problem}
              </span>
            )}
          </>
        }
      >
        <Switch
          checked={settings.global_shortcut}
          onCheckedChange={(global_shortcut) => void changeVoiceSettings({ global_shortcut })}
          label="Scorciatoia anche in secondo piano"
        />
      </SettingRow>
    </>
  );
}

function SpeakingRows({ status }: { status: VoiceStatus }) {
  const conversing = useStore(voiceStore, (s) => s.phase !== "off");
  const { settings, voices, speaking_voice } = status;
  const missing = settings.voice !== null && settings.voice !== speaking_voice;
  if (speaking_voice === null) {
    return <p className="max-w-[58ch] py-3 text-[12px] text-status-attention">{NO_VOICE}</p>;
  }
  return (
    <SettingRow
      title="Voce che risponde"
      help={missing ? "La voce scelta non è su questo PC: ne parla una italiana." : "Le voci sono quelle di Windows."}
    >
      <select
        aria-label="Voce che risponde"
        value={speaking_voice}
        onChange={(e) => void changeVoiceSettings({ voice: e.target.value })}
        className={rowSelectClass}
      >
        {voices.map((voice) => (
          <option key={voice.id} value={voice.id}>
            {voice.name} ({voice.language})
          </option>
        ))}
      </select>
      <select
        aria-label="Velocità della voce"
        value={settings.rate}
        onChange={(e) => void changeVoiceSettings({ rate: Number(e.target.value) })}
        className={rowSelectClass}
      >
        {withCurrent(RATES, settings.rate).map((rate) => (
          <option key={rate} value={rate}>
            Velocità {rate}%
          </option>
        ))}
      </select>
      <Button size="sm" variant="outline" disabled={conversing} onClick={() => void previewVoice()}>
        <Play />
        Ascolta
      </Button>
    </SettingRow>
  );
}

function ComponentsRow({ status }: { status: VoiceStatus }) {
  const installing = useStore(voiceStore, (s) => s.install !== null);
  const conversing = useStore(voiceStore, (s) => s.phase !== "off");
  return (
    <SettingRow
      title={`Spazio occupato: ${formatSize(status.disk_bytes)}`}
      help="Il motore di ascolto e i suoi modelli. Si possono riscaricare in qualsiasi momento."
    >
      {(installing || !voiceInstalled(status)) && status.unavailable_reason === null && (
        <Button size="sm" variant="outline" onClick={openVoiceInstall}>
          <Download />
          {installing ? "Download in corso…" : `Installa (${formatSize(voiceDownloadBytes(status))})…`}
        </Button>
      )}
      {status.disk_bytes > 0 && (
        <Button size="sm" variant="outline" disabled={installing || conversing} onClick={() => void removeVoice()}>
          <Trash2 />
          Elimina
        </Button>
      )}
    </SettingRow>
  );
}

/** App › Generale › Conversazione a voce: come si parla, la voce che risponde, i componenti. */
export default function VoiceSection() {
  const status = useStore(voiceStore, (s) => s.status);

  useEffect(refreshVoiceStatus, []);

  return (
    <>
      <SettingsGroup>Conversazione a voce</SettingsGroup>
      <p className="max-w-[58ch] text-[12px] text-muted-foreground">
        Parli con l'assistente e ti risponde a voce. Ascolto e voce restano su questo PC: all'assistente arriva solo il
        testo. Le scelte valgono dalla prossima conversazione.
      </p>
      {status?.unavailable_reason && (
        <p className="mt-1 max-w-[58ch] text-[12px] text-status-attention">{status.unavailable_reason}</p>
      )}
      {status && status.unavailable_reason === null && (
        <>
          <ListeningRows status={status} />
          <SpeakingRows status={status} />
        </>
      )}
      {status && (status.unavailable_reason === null || status.disk_bytes > 0) && <ComponentsRow status={status} />}
    </>
  );
}
