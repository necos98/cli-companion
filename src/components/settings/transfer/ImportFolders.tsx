import { useState } from "react";
import type { TransferPlace } from "../../../bindings/TransferPlace";
import { changeImport } from "../../../app/actions/transfer";
import { isSamePlace, mappedRoot, withMapping } from "../../../lib/transfer";
import type { ImportDraft } from "../../../lib/transfer";
import { Button } from "../../ui/button";
import { SettingsGroup, workspaceWhere } from "../shared";
import FolderChooser from "./FolderChooser";

/** Le cartelle che contengono i progetti: cambiandone una si spostano tutti i suoi workspace. */
export default function ImportFolders({ roots, draft }: { roots: readonly TransferPlace[]; draft: ImportDraft }) {
  const [editing, setEditing] = useState<TransferPlace | null>(null);
  if (roots.length === 0) return null;

  const change = (from: TransferPlace, to: TransferPlace | null) => {
    changeImport((d) => withMapping(d, from, to));
    setEditing(null);
  };

  return (
    <>
      <SettingsGroup>Cartelle dei progetti</SettingsGroup>
      <p className="text-[12px] text-muted-foreground">
        Se su questo PC i progetti stanno altrove, cambia la cartella che li contiene: vale per tutti quelli che ci sono
        dentro.
      </p>
      <ul className="divide-y">
        {roots.map((root) => {
          const where = workspaceWhere(root);
          const target = mappedRoot(draft, root);
          return (
            <li key={where} className="py-2 text-[12px]">
              <div className="flex flex-wrap items-center gap-2">
                <span className="min-w-0 flex-1 break-all font-mono">
                  {where}
                  {target && <span className="block text-status-finished">→ {workspaceWhere(target)}</span>}
                </span>
                {target && (
                  <Button
                    type="button"
                    size="sm"
                    variant="ghost"
                    aria-label={`Ripristina ${where}`}
                    onClick={() => change(root, null)}
                  >
                    Ripristina
                  </Button>
                )}
                <Button
                  type="button"
                  size="sm"
                  variant="outline"
                  aria-label={`Cambia ${where}`}
                  onClick={() => setEditing(root)}
                >
                  Cambia…
                </Button>
              </div>
              {editing && isSamePlace(editing, root) && (
                <FolderChooser
                  label={`Nuova cartella al posto di ${where}`}
                  current={target ?? root}
                  onChoose={(to) => change(root, to)}
                  onCancel={() => setEditing(null)}
                />
              )}
            </li>
          );
        })}
      </ul>
    </>
  );
}
