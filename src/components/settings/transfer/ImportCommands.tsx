import type { PermissionMode } from "../../../bindings/PermissionMode";
import type { TransferWorkspaceCommands } from "../../../bindings/TransferWorkspaceCommands";
import { cn } from "../../../lib/utils";
import { workerPermissionLabel } from "../../../lib/workerPermission";
import { SettingsGroup } from "../shared";
import { scrollListClass } from "./parts";

function Permission({ mode }: { mode: PermissionMode }) {
  return (
    <span className={mode === "bypass" ? "font-medium text-destructive" : undefined}>
      {workerPermissionLabel(mode)}
      {mode === "bypass" && ": i worker eseguono qualsiasi comando senza chiedere"}
    </span>
  );
}

interface Props {
  commands: readonly TransferWorkspaceCommands[];
  /** Permesso dei worker dei nuovi workspace, se il file lo contiene. */
  defaultPermission: PermissionMode | null;
}

/** Ciò che il file permetterà di eseguire: chi importa lo deve vedere prima di confermare. */
export default function ImportCommands({ commands, defaultPermission }: Props) {
  return (
    <>
      <SettingsGroup>Comandi e permessi</SettingsGroup>
      <p className="text-[12px] text-muted-foreground">
        L'import non ne esegue nessuno, ma l'app potrà usarli quando apri una sessione o avvii un task. Controlla di
        riconoscerli, soprattutto se il file non l'hai creato tu.
      </p>
      {defaultPermission && (
        <p className="mt-2 text-[12px]">
          Worker dei nuovi workspace: <Permission mode={defaultPermission} />
        </p>
      )}
      {commands.length > 0 && (
        <ul tabIndex={0} aria-label="Comandi e permessi per workspace" className={cn(scrollListClass, "max-h-80")}>
          {commands.map(({ id, workspace, permission, allow, commands: listed }) => (
            <li key={id} className="py-2 text-[12px]">
              <span className="font-medium">{workspace}</span> · worker: <Permission mode={permission} />
              {allow.map((rule) => (
                <span key={rule} className="block break-all text-[11px] text-muted-foreground">
                  Sempre permesso · <code>{rule}</code>
                </span>
              ))}
              {listed.map(({ place, command }, index) => (
                <span key={index} className="block whitespace-pre-wrap break-all text-[11px] text-muted-foreground">
                  {place} · <code className="text-foreground">{command}</code>
                </span>
              ))}
            </li>
          ))}
        </ul>
      )}
    </>
  );
}
