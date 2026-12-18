import type { TransferExportPreview } from "../../../bindings/TransferExportPreview";
import type { TransferExportedWorkspace } from "../../../bindings/TransferExportedWorkspace";
import { saveExport } from "../../../app/actions/transfer";
import { cn } from "../../../lib/utils";
import { transferStore } from "../../../stores/transfer";
import { Button } from "../../ui/button";
import { Pill } from "../shared";
import { Names, Panel, scrollListClass, TextList } from "./parts";

function ExportedWorkspace({ workspace }: { workspace: TransferExportedWorkspace }) {
  const { name, archived, repositories, manual } = workspace;
  return (
    <li className="py-1.5 text-[12px]">
      <span className="flex flex-wrap items-center gap-2">
        <span className="font-medium">{name}</span>
        {archived && <Pill>Archiviato</Pill>}
        {manual.length > 0 && <span className="text-status-attention">Da copiare a mano</span>}
      </span>
      {repositories.map(({ repo, address, branch }) => (
        <span key={repo} className="block break-all font-mono text-[11px] text-muted-foreground">
          {repo !== "." && `${repo}: `}
          {address}
          {branch && ` · ${branch}`}
        </span>
      ))}
      {manual.map((reason) => (
        <span key={reason} className="block text-[11px] text-muted-foreground">
          {reason}
        </span>
      ))}
    </li>
  );
}

/** Cosa conterrà il file e cosa no, prima di salvarlo. */
export default function ExportPanel({ preview, busy }: { preview: TransferExportPreview; busy: boolean }) {
  const { workspaces, settings, roles, skills, exclusions, suspects, notices } = preview;
  return (
    <Panel title="Cosa contiene il file">
      <Names label="Impostazioni" names={settings} />
      <Names label="Ruoli" names={roles} />
      <Names label="Skill" names={skills} />
      <p className="mt-3 text-[12px] font-medium">Workspace ({workspaces.length})</p>
      {workspaces.length > 0 && (
        <ul tabIndex={0} aria-label="Workspace nel file" className={cn(scrollListClass, "max-h-60")}>
          {workspaces.map((workspace) => (
            <ExportedWorkspace key={workspace.id} workspace={workspace} />
          ))}
        </ul>
      )}
      <TextList label="Da sapere" items={notices} tone="attention" />
      <TextList label="Cosa non contiene" items={exclusions.map(({ what, why }) => `${what}: ${why}`)} />
      <p className="mt-3 text-[12px] text-muted-foreground">
        Regole, avvii, comandi e skill si salvano come li hai scritti. Se contengono password o token, toglili prima di
        salvare: chi apre il file li legge.
      </p>
      <TextList
        label="Potrebbero contenere un segreto: controllali"
        items={suspects.map(({ place, reason }) => `${place}: ${reason}`)}
        tone="attention"
      />
      <div className="mt-4 flex justify-end gap-2">
        <Button type="button" size="sm" variant="outline" disabled={busy} onClick={transferStore.closed}>
          Annulla
        </Button>
        <Button type="button" size="sm" disabled={busy} onClick={() => void saveExport()}>
          {suspects.length > 0 ? "Salva comunque…" : "Salva il file…"}
        </Button>
      </div>
    </Panel>
  );
}
