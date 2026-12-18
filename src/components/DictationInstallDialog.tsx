import { useState } from "react";
import { cancelDictationInstall, closeDictationInstall, installDictation } from "../app/actions/dictationInstall";
import { formatSize } from "../lib/chatAttachments";
import { DICTATION_READY, MODEL_TEXTS, dictationInstalled, downloadBytes } from "../lib/dictation";
import { useStore } from "../hooks/useStore";
import type { DictationModel } from "../bindings/DictationModel";
import type { DictationStatus } from "../bindings/DictationStatus";
import { dictationStore } from "../stores/dictation";
import type { DictationInstall } from "../stores/dictation";
import { uiStore } from "../stores/ui";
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

/** Cosa si scarica, quanto pesa e da dove: il consenso si dà sapendolo. */
function ConsentStep({ status, error }: { status: DictationStatus; error: string | null }) {
  const [model, setModel] = useState<DictationModel>(status.settings.model);
  const bytes = downloadBytes(status, model);
  return (
    <>
      <DialogHeader>
        <DialogTitle>Installa la dettatura vocale</DialogTitle>
        <DialogDescription>
          La voce si trascrive su questo PC con whisper.cpp: l'audio non esce dal computer. Il motore e il modello si
          scaricano una volta sola, poi la dettatura funziona anche senza rete.
        </DialogDescription>
      </DialogHeader>
      <DialogBody>
        <fieldset className="flex flex-col gap-2">
          <legend className="mb-1.5 text-xs font-semibold">Modello</legend>
          {status.models.map((m) => (
            <label
              key={m.model}
              className="flex cursor-pointer items-start gap-2.5 rounded-md border p-2.5 text-[13px] has-checked:border-ring has-focus-visible:ring-1 has-focus-visible:ring-ring"
            >
              <input
                type="radio"
                name="dictation-model"
                className="mt-0.5"
                checked={model === m.model}
                onChange={() => setModel(m.model)}
              />
              <span>
                <b className="block font-medium">
                  {MODEL_TEXTS[m.model].label} · {m.installed ? "già installato" : formatSize(m.bytes)}
                </b>
                <span className="text-[12px] text-muted-foreground">{MODEL_TEXTS[m.model].help}</span>
              </span>
            </label>
          ))}
        </fieldset>
        <dl className="flex flex-col gap-1 break-words text-[12px] text-muted-foreground">
          {!status.engine_installed && (
            <div>
              <dt className="inline font-medium text-foreground">
                Motore whisper.cpp {status.engine_version} ({formatSize(status.engine_bytes)}):{" "}
              </dt>
              <dd className="inline">{status.engine_source}</dd>
            </div>
          )}
          <div>
            <dt className="inline font-medium text-foreground">Modello: </dt>
            <dd className="inline">{status.models_source}</dd>
          </div>
        </dl>
        <p className="text-[12px] text-muted-foreground">
          Entrambi hanno licenza MIT. I file si eliminano da App › Generale › Dettatura vocale.
        </p>
        {error && (
          <p role="alert" className="text-xs text-destructive">
            {error}
          </p>
        )}
      </DialogBody>
      <DialogFooter className="gap-2 sm:gap-0">
        <Button variant="outline" onClick={closeDictationInstall}>
          Non ora
        </Button>
        <Button onClick={() => void installDictation(model)}>
          {bytes > 0 ? `Scarica e installa (${formatSize(bytes)})` : "Usa questo modello"}
        </Button>
      </DialogFooter>
    </>
  );
}

function ProgressStep({ install }: { install: DictationInstall }) {
  const { progress } = install;
  const percent = progress ? Math.floor((progress.done_bytes / progress.total_bytes) * 100) : 0;
  const step = progress?.step === "verifying" ? "Controllo dei file…" : "Download in corso…";
  return (
    <>
      <DialogHeader>
        <DialogTitle>Installazione della dettatura</DialogTitle>
        <DialogDescription>Puoi chiudere questa finestra: il download continua.</DialogDescription>
      </DialogHeader>
      <DialogBody className="gap-2">
        <p role="status" className="text-[13px]">
          {step}
        </p>
        <div
          role="progressbar"
          aria-label="Avanzamento del download"
          aria-valuemin={0}
          aria-valuemax={100}
          aria-valuenow={percent}
          className="h-2 overflow-hidden rounded-full bg-muted"
        >
          <div className="h-full bg-primary transition-[width]" style={{ width: `${percent}%` }} />
        </div>
        {progress && (
          <p className="text-[12px] tabular-nums text-muted-foreground">
            {formatSize(progress.done_bytes)} di {formatSize(progress.total_bytes)} · {percent}%
          </p>
        )}
      </DialogBody>
      <DialogFooter>
        <Button variant="outline" onClick={cancelDictationInstall}>
          Annulla il download
        </Button>
      </DialogFooter>
    </>
  );
}

function ReadyStep() {
  return (
    <>
      <DialogHeader>
        <DialogTitle>{DICTATION_READY}</DialogTitle>
        <DialogDescription>
          Il testo arriva nel messaggio al cursore: lo rileggi e lo invii tu. Modello e lingua si cambiano in App ›
          Generale.
        </DialogDescription>
      </DialogHeader>
      <DialogFooter>
        <Button onClick={closeDictationInstall}>Chiudi</Button>
      </DialogFooter>
    </>
  );
}

function currentStep(status: DictationStatus, install: DictationInstall | null, error: string | null) {
  if (install) return <ProgressStep install={install} />;
  if (dictationInstalled(status)) return <ReadyStep />;
  return <ConsentStep status={status} error={error} />;
}

/** Primo uso della dettatura (o modello non ancora scaricato): consenso, avanzamento, errori. */
export default function DictationInstallDialog() {
  const open = useStore(uiStore, (s) => s.dictationInstallOpen);
  const status = useStore(dictationStore, (s) => s.status);
  const install = useStore(dictationStore, (s) => s.install);
  const error = useStore(dictationStore, (s) => s.installError);
  return (
    <Dialog
      open={open && status !== null}
      onOpenChange={(next) => {
        if (!next) closeDictationInstall();
      }}
    >
      <DialogContent className={DIALOG_COMPACT}>{status && currentStep(status, install, error)}</DialogContent>
    </Dialog>
  );
}
