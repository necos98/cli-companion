import { useEffect } from "react";
import { addSearchFolder, loadSearchFolders, removeSearchFolder } from "../../app/actions/projectDiscovery";
import { SEARCH_FOLDERS_SAVE_KEY, trackSave } from "../../app/actions/settingsSave";
import { useStore } from "../../hooks/useStore";
import { report } from "../../lib/errors";
import { projectDiscoveryStore } from "../../stores/projectDiscovery";
import SearchFolderList from "../new-projects/SearchFolderList";
import { SettingRow, SettingsGroup } from "./shared";

const save = (op: () => Promise<void>) =>
  void trackSave("salvataggio delle cartelle di ricerca", op, SEARCH_FOLDERS_SAVE_KEY);

/** App › Workspace, gruppo “Ricerca dei progetti”: le cartelle da cui “Nuovo workspace” propone i progetti. */
export default function SearchFoldersGroup() {
  const folders = useStore(projectDiscoveryStore, (s) => s.folders);
  const loadError = useStore(projectDiscoveryStore, (s) => s.loadError);

  useEffect(() => {
    void loadSearchFolders();
  }, []);

  return (
    <>
      <SettingsGroup>Ricerca dei progetti</SettingsGroup>
      <SettingRow
        stack
        title="Cartelle controllate"
        help={
          folders?.automatic === false
            ? "“Nuovo workspace” propone le loro sottocartelle non ancora aggiunte. Togliendole tutte torna la cartella automatica."
            : "“Nuovo workspace” propone le sottocartelle non ancora aggiunte. Finché non ne scegli tu, vale la cartella che contiene più workspace."
        }
      >
        {!folders && !loadError && <p className="text-[12px] text-muted-foreground">Caricamento…</p>}
        {loadError && <p className="text-xs text-destructive">{loadError}</p>}
        {folders && (
          <SearchFolderList
            folders={folders}
            onAdd={(path) => save(() => addSearchFolder(path))}
            onRemove={(path) => save(() => removeSearchFolder(path))}
            onError={(e) => report("scelta della cartella di ricerca", e, { notify: true })}
          />
        )}
      </SettingRow>
    </>
  );
}
