import { startVoiceInPanel } from "../app/actions/voice";
import { cancelVoiceInstall, closeVoiceInstall, installVoice } from "../app/actions/voiceSetup";
import { formatSize } from "../lib/chatAttachments";
import { voiceDownloadBytes, voiceInstalled } from "../lib/voiceStatus";
import { useStore } from "../hooks/useStore";
import type { VoiceStatus } from "../bindings/VoiceStatus";
import { voiceStore } from "../stores/voice";
import type { VoiceState } from "../stores/voice";
import InstallProgressBody from "./InstallProgressBody";
import {
  DIALOG_COMPACT,
  Dialog,
  DialogBody,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "./ui/dialog";
import { Button } from "./ui/button";

/** Cosa si scarica, quanto pesa, da dove e con che licenza: il consenso si dà sapendolo. */
function ConsentStep({ status, error }: { status: VoiceStatus; error: string | null }) {
  return (
    <>
      <DialogHeader>
        <DialogTitle>Parla con l'assistente</DialogTitle>
        <DialogDescription>
          Per capire ciò che dici servono questi componenti, da scaricare una volta sola. La tua voce resta su questo
          PC: all'assistente arriva solo il testo. Le risposte le legge una voce di Windows.
        </DialogDescription>
      </DialogHeader>
      <DialogBody>
        <ul className="flex flex-col gap-2 break-words text-[12px] text-muted-foreground">
          {status.components.map((c) => (
            <li key={c.title}>
              <b className="block text-[13px] font-medium text-foreground">
                {c.title} · {c.installed ? "già installato" : formatSize(c.bytes)}
              </b>
              Licenza {c.licence}. {c.source}
            </li>
          ))}
        </ul>
        <p className="text-[12px] text-muted-foreground">
          Durante la conversazione occupano circa 1 GB di memoria, liberata alla fine. Si eliminano da App › Generale ›
          Conversazione a voce.
        </p>
        {error && (
          <p role="alert" className="text-xs text-destructive">
            {error}
          </p>
        )}
      </DialogBody>
      <DialogFooter className="gap-2 sm:gap-0">
        <Button variant="outline" onClick={closeVoiceInstall}>
          Non ora
        </Button>
        <Button onClick={() => void installVoice()}>
          Scarica e installa ({formatSize(voiceDownloadBytes(status))})
        </Button>
      </DialogFooter>
    </>
  );
}

function ProgressStep({ install }: { install: NonNullable<VoiceState["install"]> }) {
  return (
    <>
      <DialogHeader>
        <DialogTitle>Installazione della voce</DialogTitle>
        <DialogDescription>Puoi chiudere questa finestra: il download continua.</DialogDescription>
      </DialogHeader>
      <DialogBody className="gap-2">
        <InstallProgressBody progress={install.progress} />
      </DialogBody>
      <DialogFooter>
        <Button variant="outline" onClick={cancelVoiceInstall}>
          Annulla il download
        </Button>
      </DialogFooter>
    </>
  );
}

function ReadyStep() {
  const start = () => {
    closeVoiceInstall();
    startVoiceInPanel();
  };
  return (
    <>
      <DialogHeader>
        <DialogTitle>Voce pronta</DialogTitle>
        <DialogDescription>
          Avvia la conversazione e parla: risponde a voce e torna ad ascoltarti. Per fermarla parla sopra la risposta, o
          spegni il microfono dalla barra del titolo. Con le cuffie funziona meglio.
        </DialogDescription>
      </DialogHeader>
      <DialogFooter className="gap-2 sm:gap-0">
        <Button variant="outline" onClick={closeVoiceInstall}>
          Chiudi
        </Button>
        <Button onClick={start}>Parla adesso</Button>
      </DialogFooter>
    </>
  );
}

function currentStep(status: VoiceStatus, install: VoiceState["install"], error: string | null) {
  if (install) return <ProgressStep install={install} />;
  if (voiceInstalled(status)) return <ReadyStep />;
  return <ConsentStep status={status} error={error} />;
}

/** Primo uso della conversazione a voce: consenso, avanzamento, errori. */
export default function VoiceInstallDialog() {
  const open = useStore(voiceStore, (s) => s.installOpen);
  const status = useStore(voiceStore, (s) => s.status);
  const install = useStore(voiceStore, (s) => s.install);
  const error = useStore(voiceStore, (s) => s.installError);
  return (
    <Dialog
      open={open && status !== null}
      onOpenChange={(next) => {
        if (!next) closeVoiceInstall();
      }}
    >
      <DialogContent className={DIALOG_COMPACT}>{status && currentStep(status, install, error)}</DialogContent>
    </Dialog>
  );
}
