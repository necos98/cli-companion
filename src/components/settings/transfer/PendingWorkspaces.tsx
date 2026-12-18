import { useState } from "react";
import type { TransferPending } from "../../../bindings/TransferPending";
import type { TransferPlace } from "../../../bindings/TransferPlace";
import { cancelClone, clonePending, locatePending, removePending } from "../../../app/actions/transfer";
import { useStore } from "../../../hooks/useStore";
import { transferStore } from "../../../stores/transfer";
import type { CloneState } from "../../../stores/transfer";
import { Button } from "../../ui/button";
import ConfirmButton from "../bots/ConfirmButton";
import { SettingsGroup, workspaceWhere } from "../shared";
import FolderChooser from "./FolderChooser";

function cloneText(clone: Exclude<CloneState, { phase: "failed" }>): string {
  if (clone.phase === "queued") return "In attesa di essere clonato…";
  const { progress } = clone;
  return progress && progress.total > 1 ? `Clonazione ${progress.current} di ${progress.total}…` : "Clonazione…";
}

function PendingRow({ pending, clone }: { pending: TransferPending; clone: CloneState | undefined }) {
  const [choosing, setChoosing] = useState(false);
  const [isEmptyFolder, setIsEmptyFolder] = useState(false);
  const { id, name, place, repositories, manual } = pending;
  const isCloning = clone !== undefined && clone.phase !== "failed";

  const choose = async (chosen: TransferPlace) => {
    setIsEmptyFolder(!(await locatePending(id, chosen)));
    setChoosing(false);
  };

  return (
    <li className="py-2.5 text-[12px]">
      <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
        <div className="min-w-0 flex-1 basis-60">
          <span className="text-[13px] font-medium">{name}</span>
          <span className="block break-all font-mono text-[11px] text-muted-foreground">{workspaceWhere(place)}</span>
          {repositories.map(({ repo, address }) => (
            <span key={repo} className="block break-all font-mono text-[11px] text-muted-foreground">
              {address}
            </span>
          ))}
          {manual.map((text) => (
            <span key={text} className="block text-[11px] text-status-attention">
              Da copiare a mano · {text}
            </span>
          ))}
        </div>
        {isCloning ? (
          <Button
            type="button"
            size="sm"
            variant="outline"
            aria-label={`Annulla il clone di ${name}`}
            onClick={() => cancelClone(id)}
          >
            Annulla
          </Button>
        ) : (
          <div className="flex flex-wrap items-center gap-2">
            {repositories.length > 0 && (
              <Button type="button" size="sm" aria-label={`Clona ${name}`} onClick={() => clonePending(id)}>
                Clona
              </Button>
            )}
            <Button
              type="button"
              size="sm"
              variant="outline"
              aria-label={`Scegli la cartella di ${name}`}
              onClick={() => setChoosing(true)}
            >
              Scegli la cartella…
            </Button>
            <ConfirmButton
              label="Togli…"
              question={`Togliere “${name}” e le sue impostazioni?`}
              confirmLabel="Togli"
              disabled={false}
              destructive
              onConfirm={() => void removePending(id)}
            />
          </div>
        )}
      </div>
      <p role="status" className="text-[12px] text-muted-foreground">
        {isCloning && cloneText(clone)}
        {!clone && isEmptyFolder && "La cartella è vuota: ora puoi clonarci il progetto."}
      </p>
      {clone?.phase === "failed" && (
        <p role="alert" className="break-words text-[12px] text-destructive">
          Non clonato: {clone.error}
        </p>
      )}
      {choosing && !isCloning && (
        <FolderChooser
          label={`Cartella di ${name}`}
          current={place}
          onChoose={choose}
          onCancel={() => setChoosing(false)}
        />
      )}
    </li>
  );
}

/** I workspace importati che non hanno ancora la loro cartella: entrano nell'elenco quando la trovano. */
export default function PendingWorkspaces({ list }: { list: readonly TransferPending[] }) {
  const clones = useStore(transferStore, (s) => s.clones);
  if (list.length === 0) return null;
  return (
    <section aria-label="Workspace da completare">
      <SettingsGroup>Workspace da completare ({list.length})</SettingsGroup>
      <p className="text-[12px] text-muted-foreground">
        Manca la loro cartella. Clona il progetto o indica dove lo hai copiato: il workspace compare con le sue
        impostazioni.
      </p>
      <ul className="divide-y">
        {list.map((pending) => (
          <PendingRow key={pending.id} pending={pending} clone={clones[pending.id]} />
        ))}
      </ul>
    </section>
  );
}
