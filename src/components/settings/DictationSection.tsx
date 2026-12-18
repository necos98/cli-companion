import { useEffect } from "react";
import { Download, Trash2 } from "lucide-react";
import { refreshDictationStatus } from "../../app/actions/dictation";
import {
  changeDictationSettings,
  openDictationInstall,
  removeDictationModel,
} from "../../app/actions/dictationInstall";
import { formatSize } from "../../lib/chatAttachments";
import { LANGUAGE_LABELS, MODEL_TEXTS, dictationInstalled, downloadBytes } from "../../lib/dictation";
import { useStore } from "../../hooks/useStore";
import type { DictationLanguage } from "../../bindings/DictationLanguage";
import type { DictationModel } from "../../bindings/DictationModel";
import type { DictationStatus } from "../../bindings/DictationStatus";
import { dictationStore } from "../../stores/dictation";
import { Button } from "../ui/button";
import { SettingRow, SettingsGroup, rowSelectClass } from "./shared";

const LANGUAGES = Object.keys(LANGUAGE_LABELS) as DictationLanguage[];

function DictationRows({ status }: { status: DictationStatus }) {
  const installing = useStore(dictationStore, (s) => s.install !== null);
  const { model, language } = status.settings;
  const installed = status.models.filter((m) => m.installed);
  return (
    <>
      <SettingRow title="Modello" help={MODEL_TEXTS[model].help}>
        <select
          aria-label="Modello della dettatura"
          value={model}
          onChange={(e) => void changeDictationSettings({ model: e.target.value as DictationModel })}
          className={rowSelectClass}
        >
          {status.models.map((m) => (
            <option key={m.model} value={m.model}>
              {MODEL_TEXTS[m.model].label} ({formatSize(m.bytes)})
            </option>
          ))}
        </select>
        {(installing || !dictationInstalled(status)) && (
          <Button size="sm" variant="outline" onClick={openDictationInstall}>
            <Download />
            {installing ? "Download in corso…" : `Installa (${formatSize(downloadBytes(status, model))})…`}
          </Button>
        )}
      </SettingRow>
      <SettingRow title="Lingua parlata">
        <select
          aria-label="Lingua della dettatura"
          value={language}
          onChange={(e) => void changeDictationSettings({ language: e.target.value as DictationLanguage })}
          className={rowSelectClass}
        >
          {LANGUAGES.map((id) => (
            <option key={id} value={id}>
              {LANGUAGE_LABELS[id]}
            </option>
          ))}
        </select>
      </SettingRow>
      <SettingRow
        title={`Spazio occupato: ${formatSize(status.disk_bytes)}`}
        help="Il motore si elimina insieme all'ultimo modello. Si possono riscaricare in qualsiasi momento."
      >
        {installed.map((m) => (
          <Button
            key={m.model}
            size="sm"
            variant="outline"
            disabled={installing}
            onClick={() => void removeDictationModel(m.model)}
          >
            <Trash2 />
            Elimina {MODEL_TEXTS[m.model].label}
          </Button>
        ))}
      </SettingRow>
    </>
  );
}

/** App › Generale › Dettatura vocale: modello, lingua e spazio su disco. */
export default function DictationSection() {
  const status = useStore(dictationStore, (s) => s.status);

  useEffect(refreshDictationStatus, []);

  return (
    <>
      <SettingsGroup>Dettatura vocale</SettingsGroup>
      <p className="max-w-[58ch] text-[12px] text-muted-foreground">
        Il microfono nel composer della chat trascrive la voce su questo PC, senza inviare l'audio fuori.
      </p>
      {status?.unavailable_reason && (
        <p className="mt-1 max-w-[58ch] text-[12px] text-status-attention">{status.unavailable_reason}</p>
      )}
      {/* I modelli già scaricati si possono eliminare anche dove la dettatura non parte. */}
      {status && (status.unavailable_reason === null || status.disk_bytes > 0) && <DictationRows status={status} />}
    </>
  );
}
