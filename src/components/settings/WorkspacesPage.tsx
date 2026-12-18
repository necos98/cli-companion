import { useMemo, useState } from "react";
import { ChevronRight } from "lucide-react";
import { Button } from "../ui/button";
import { api } from "../../lib/tauri";
import type { Workspace } from "../../lib/tauri";
import { removeWorkspace, workspaceUpdated } from "../../app/actions/workspaces";
import { trackSave } from "../../app/actions/settingsSave";
import { errorMessage } from "../../lib/errors";
import { settingsWorkspaces } from "../../lib/settingsWorkspaces";
import { cleanGroupName, groupKeyOf } from "../../lib/workspaceGroups";
import { useStore } from "../../hooks/useStore";
import { uiStore } from "../../stores/ui";
import { workspacesStore } from "../../stores/workspaces";
import NewWorkspaceDefaults from "./NewWorkspaceDefaults";
import SearchFoldersGroup from "./SearchFoldersGroup";
import { SettingRow, SettingsGroup, workspaceWhere } from "./shared";

/**
 * App › Workspace: in cima i predefiniti dei nuovi workspace e le cartelle in cui si cercano i progetti, poi tutti i
 * workspace nell'ordine della tendina (`WorkspaceSelect`), archiviati compresi, con il collegamento alle loro
 * impostazioni.
 */
export default function WorkspacesPage() {
  const list = useStore(workspacesStore, (s) => s.list);
  const { active, archived } = useMemo(() => settingsWorkspaces(list), [list]);
  const [confirmingId, setConfirmingId] = useState<string | null>(null);
  const [removing, setRemoving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const open = (id: string) => uiStore.openSettings("w-general", id);

  const restore = (id: string) => {
    setConfirmingId(null);
    void trackSave("ripristino del workspace", async () => workspaceUpdated(await api.setWorkspaceArchived(id, false)));
  };

  const remove = async (id: string) => {
    setRemoving(true);
    setError(null);
    try {
      await removeWorkspace(id);
      setConfirmingId(null);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setRemoving(false);
    }
  };

  const settingsButton = (id: string) => (
    <Button size="sm" variant="outline" onClick={() => open(id)}>
      Impostazioni
      <ChevronRight />
    </Button>
  );

  const activeRow = (ws: Workspace) => (
    <SettingRow key={ws.id} title={ws.name} help={<span className="font-mono">{workspaceWhere(ws)}</span>}>
      {settingsButton(ws.id)}
    </SettingRow>
  );

  return (
    <div className="flex flex-col">
      <NewWorkspaceDefaults />
      <SearchFoldersGroup />

      <SettingsGroup>I tuoi workspace</SettingsGroup>
      {active.length === 0 && archived.length === 0 && (
        <p className="text-[13px] text-muted-foreground">Nessun workspace. Aggiungi una cartella dalla sidebar.</p>
      )}
      {active.map((block) =>
        block.kind === "workspace" ? (
          activeRow(block.ws)
        ) : (
          <div key={`group:${block.key}`} role="group" aria-label={block.name} className="border-b py-3.5">
            <h4 className="text-[13px] font-medium text-muted-foreground">{block.name}</h4>
            <div className="ml-1 mt-1.5 border-l pl-4">{block.shown.map(activeRow)}</div>
          </div>
        ),
      )}

      {archived.length > 0 && <SettingsGroup>Archiviati</SettingsGroup>}
      {archived.map((ws) => (
        <SettingRow
          key={ws.id}
          title={ws.name}
          help={
            <>
              Coda ferma, nascosto dalla sidebar · <span className="font-mono">{workspaceWhere(ws)}</span>
              {groupKeyOf(ws) !== null && (
                <span className="block">Ripristinato, torna nel gruppo “{cleanGroupName(ws.group ?? "")}”</span>
              )}
            </>
          }
        >
          {confirmingId === ws.id ? (
            <>
              <span className="text-xs">Rimuovere da cli-companion?</span>
              <Button size="sm" variant="destructive" disabled={removing} onClick={() => void remove(ws.id)}>
                Sì, rimuovi
              </Button>
              <Button size="sm" variant="secondary" onClick={() => setConfirmingId(null)}>
                No
              </Button>
            </>
          ) : (
            <>
              {settingsButton(ws.id)}
              <Button size="sm" variant="outline" onClick={() => restore(ws.id)}>
                Ripristina
              </Button>
              <Button
                size="sm"
                variant="outline"
                className="text-destructive"
                onClick={() => {
                  setError(null);
                  setConfirmingId(ws.id);
                }}
              >
                Rimuovi
              </Button>
            </>
          )}
        </SettingRow>
      ))}
      {error && <p className="pt-2 text-xs text-destructive">{error}</p>}
    </div>
  );
}
