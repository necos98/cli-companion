import { useEffect } from "react";
import { loadPendingWorkspaces, openImport, prepareExport } from "../../app/actions/transfer";
import { useStore } from "../../hooks/useStore";
import { transferStore } from "../../stores/transfer";
import type { TransferBusy } from "../../stores/transfer";
import { Button } from "../ui/button";
import { SettingRow } from "./shared";
import ExportPanel from "./transfer/ExportPanel";
import ImportPanel from "./transfer/ImportPanel";
import PendingWorkspaces from "./transfer/PendingWorkspaces";
import SummaryPanel from "./transfer/SummaryPanel";

const BUSY_TEXTS: Record<TransferBusy, string> = {
  prepare: "Lettura della configurazione e dei repository…",
  save: "Salvataggio…",
  open: "Controllo del file…",
  apply: "Importazione…",
};

/** App › Backup e trasferimento: la configurazione in un file, da ritrovare su un altro PC. */
export default function TransferPage() {
  const { busy, error, exported, savedPath, opened, summary, pending, pendingError } = useStore(transferStore);
  const isBusy = busy !== null;

  useEffect(() => {
    void loadPendingWorkspaces();
  }, []);

  return (
    <>
      <SettingRow
        title="Esporta la configurazione"
        help="Un solo file con workspace, gruppi, regole, avvii, ruoli, skill e impostazioni. Prima di salvarlo vedi cosa contiene."
      >
        <Button type="button" size="sm" variant="outline" disabled={isBusy} onClick={() => void prepareExport()}>
          Esporta…
        </Button>
      </SettingRow>
      <SettingRow
        title="Importa una configurazione"
        help="Apri un file esportato da cli-companion. Vedi cosa cambierebbe e scegli le cartelle prima di applicarlo."
      >
        <Button type="button" size="sm" variant="outline" disabled={isBusy} onClick={() => void openImport()}>
          Importa…
        </Button>
      </SettingRow>

      <p role="status" className="min-h-5 pt-2 text-[12px] text-muted-foreground">
        {busy && BUSY_TEXTS[busy]}
        {!busy && savedPath && (
          <>
            Configurazione salvata in <span className="break-all font-mono">{savedPath}</span>
          </>
        )}
      </p>
      {error && (
        <p role="alert" className="text-[12px] text-destructive">
          {error}
        </p>
      )}

      {exported && <ExportPanel key={exported.id} preview={exported} busy={isBusy} />}
      {opened && <ImportPanel key={opened.preview.id} opened={opened} busy={isBusy} />}
      {summary && <SummaryPanel summary={summary} />}

      {pendingError && (
        <div role="alert" className="mt-4 flex flex-wrap items-center gap-2 text-[12px] text-destructive">
          {pendingError}
          <Button type="button" size="sm" variant="outline" onClick={() => void loadPendingWorkspaces()}>
            Riprova
          </Button>
        </div>
      )}
      {pending && <PendingWorkspaces list={pending} />}
    </>
  );
}
