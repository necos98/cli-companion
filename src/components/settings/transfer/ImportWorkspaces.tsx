import { useState } from "react";
import type { TransferOutcome } from "../../../bindings/TransferOutcome";
import type { TransferPlannedWorkspace } from "../../../bindings/TransferPlannedWorkspace";
import { changeImport } from "../../../app/actions/transfer";
import {
  CHOICE_LABELS,
  OUTCOME_LABELS,
  cloneable,
  rowChoice,
  rowChoices,
  withAllClones,
  withPlace,
  withRowChoice,
} from "../../../lib/transfer";
import type { ImportDraft, RowChoice } from "../../../lib/transfer";
import { cn } from "../../../lib/utils";
import { Button } from "../../ui/button";
import { SettingsGroup, rowSelectClass, workspaceWhere } from "../shared";
import FolderChooser from "./FolderChooser";

const OUTCOME_CLASSES: Record<TransferOutcome, string> = {
  found: "text-status-finished",
  clone: "text-foreground",
  choose: "text-status-attention",
  existing: "text-muted-foreground",
};

function WorkspaceRow({ planned, draft }: { planned: TransferPlannedWorkspace; draft: ImportDraft }) {
  const [choosing, setChoosing] = useState(false);
  const { id, name, place, outcome, reason, existing_name, repositories, manual } = planned;
  const isChosen = draft.places[id] !== undefined;

  return (
    <li className="py-2.5 text-[12px]">
      <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
        <div className="min-w-0 flex-1 basis-60">
          <span className="text-[13px] font-medium">{name}</span>{" "}
          <span className={OUTCOME_CLASSES[outcome]}>
            · {OUTCOME_LABELS[outcome]}
            {existing_name && existing_name !== name && ` (“${existing_name}”)`}
          </span>
          <span className="block break-all font-mono text-[11px] text-muted-foreground">{workspaceWhere(place)}</span>
          {reason && <span className="block text-[11px] text-muted-foreground">{reason}</span>}
          {outcome === "clone" &&
            repositories.map(({ repo, address }) => (
              <span key={repo} className="block break-all font-mono text-[11px] text-muted-foreground">
                {address}
              </span>
            ))}
          {(outcome === "clone" || outcome === "choose") &&
            manual.map((text) => (
              <span key={text} className="block text-[11px] text-status-attention">
                Da copiare a mano · {text}
              </span>
            ))}
        </div>
        {(isChosen || outcome !== "existing") && (
          <Button
            type="button"
            size="sm"
            variant="ghost"
            aria-label={isChosen ? `Torna alla cartella proposta per ${name}` : `Scegli la cartella di ${name}`}
            onClick={() => (isChosen ? changeImport((d) => withPlace(d, id, null)) : setChoosing(true))}
          >
            {isChosen ? "Cartella proposta" : "Altra cartella…"}
          </Button>
        )}
        <select
          aria-label={`Cosa fare di ${name}`}
          className={cn(rowSelectClass, "w-52")}
          value={rowChoice(draft, planned)}
          onChange={(e) => changeImport((d) => withRowChoice(d, id, e.target.value as RowChoice))}
        >
          {rowChoices(outcome).map((choice) => (
            <option key={choice} value={choice}>
              {CHOICE_LABELS[choice]}
            </option>
          ))}
        </select>
      </div>
      {choosing && (
        <FolderChooser
          label={`Cartella di ${name}`}
          current={place}
          onChoose={(chosen) => {
            changeImport((d) => withPlace(d, id, chosen));
            setChoosing(false);
          }}
          onCancel={() => setChoosing(false)}
        />
      )}
    </li>
  );
}

interface Props {
  plan: readonly TransferPlannedWorkspace[];
  draft: ImportDraft;
}

/** L'esito di ogni workspace del file su questo PC, e cosa farne. */
export default function ImportWorkspaces({ plan, draft }: Props) {
  const toClone = cloneable(draft, plan);
  const allCloned = toClone.every((id) => draft.clones.includes(id));
  return (
    <>
      <SettingsGroup>Workspace ({plan.length})</SettingsGroup>
      {plan.length === 0 && <p className="text-[12px] text-muted-foreground">Il file non contiene workspace.</p>}
      {toClone.length > 0 && (
        <div className="flex flex-wrap items-center gap-2 py-1 text-[12px] text-muted-foreground">
          <span className="min-w-0 flex-1 basis-60">
            I progetti da clonare si scaricano uno alla volta, dopo l'import. Nessun comando di preparazione viene
            eseguito.
          </span>
          <Button
            type="button"
            size="sm"
            variant="outline"
            onClick={() => changeImport((d) => withAllClones(d, plan, !allCloned))}
          >
            {allCloned ? "Non clonare nessuno" : `Clona tutti (${toClone.length})`}
          </Button>
        </div>
      )}
      <ul className="divide-y">
        {plan.map((planned) => (
          <WorkspaceRow key={planned.id} planned={planned} draft={draft} />
        ))}
      </ul>
    </>
  );
}
