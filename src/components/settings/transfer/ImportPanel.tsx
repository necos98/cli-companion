import type { TransferPlatform } from "../../../bindings/TransferPlatform";
import { applyImport, changeImport } from "../../../app/actions/transfer";
import { transferStore } from "../../../stores/transfer";
import type { OpenImport } from "../../../stores/transfer";
import { Button } from "../../ui/button";
import ConfirmButton from "../bots/ConfirmButton";
import { SettingRow, rowSelectClass } from "../shared";
import ImportCommands from "./ImportCommands";
import ImportFolders from "./ImportFolders";
import ImportWorkspaces from "./ImportWorkspaces";
import { Names, Panel, TextList } from "./parts";

const PLATFORMS: Record<TransferPlatform, string> = { windows: "Windows", linux: "Linux" };

/** Un export aperto: cosa porta, dove andrà e cosa potrà eseguire. Nulla cambia fino alla conferma. */
export default function ImportPanel({ opened, busy }: { opened: OpenImport; busy: boolean }) {
  const { preview, draft, plan, planning, planError } = opened;
  return (
    <Panel title="Cosa importare">
      <p className="mt-1 text-[12px] text-muted-foreground">
        <span className="break-all font-mono">{preview.file_name}</span> · creato il{" "}
        {new Date(preview.created_at).toLocaleString("it-IT")} su {PLATFORMS[preview.platform]} con cli-companion{" "}
        {preview.app_version}
      </p>
      <TextList label="Da sapere" items={preview.notices} tone="attention" />

      <SettingRow
        title="Impostazioni generali"
        className="mt-2"
        help={
          draft.replace
            ? "Quelle del file prendono il posto di quelle di questo PC, compresi suoni e skill con lo stesso nome."
            : "Si aggiunge ciò che manca: quello che hai già cambiato su questo PC resta com'è."
        }
      >
        <select
          aria-label="Impostazioni generali"
          className={rowSelectClass}
          value={draft.replace ? "replace" : "merge"}
          onChange={(e) => {
            const replace = e.target.value === "replace";
            changeImport((d) => ({ ...d, replace }));
          }}
        >
          <option value="merge">Unisci a quelle di questo PC</option>
          <option value="replace">Sostituisci quelle di questo PC</option>
        </select>
      </SettingRow>
      <Names label="Impostazioni" names={preview.settings} />
      <Names label="Ruoli" names={preview.roles} />
      <Names label="Skill" names={preview.skills} />

      <ImportFolders roots={preview.roots} draft={draft} />
      {plan && <ImportWorkspaces plan={plan} draft={draft} />}
      <p role="status" className="min-h-5 text-[12px] text-muted-foreground">
        {planning && "Controllo delle cartelle…"}
      </p>
      {planError && (
        <p role="alert" className="text-[12px] text-destructive">
          {planError}
        </p>
      )}

      <ImportCommands commands={preview.commands} defaultPermission={preview.default_permission} />

      <p className="mt-4 text-[12px] text-muted-foreground">
        Prima di applicare si salva una copia della configurazione di adesso. Se qualcosa non riesce, torna tutto
        com'era.
      </p>
      <div className="mt-3 flex flex-wrap justify-end gap-2">
        <Button type="button" size="sm" variant="outline" disabled={busy} onClick={transferStore.closed}>
          Annulla
        </Button>
        <ConfirmButton
          label="Importa…"
          question={draft.replace ? "Sostituire le impostazioni di questo PC?" : "Applicare l'import?"}
          confirmLabel="Importa"
          disabled={busy || planning || plan === null || planError !== null}
          onConfirm={() => void applyImport()}
        />
      </div>
    </Panel>
  );
}
