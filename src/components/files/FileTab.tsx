import { useState } from "react";
import type { Workspace } from "../../lib/tauri";
import type { PanelWidthMode } from "../../lib/taskPanelView";
import FileBrowser from "./FileBrowser";
import FileViewSelect from "./FileViewSelect";
import { useFileViews } from "./useFileViews";

export interface FileTabProps {
  workspace: Workspace;
  /** Il pannello e' in modalita' larga: con un file scelto mostra l'anteprima a destra. */
  wide: boolean;
  setWidth: (mode: PanelWidthMode) => void;
}

/**
 * Tab File del pannello del workspace (sola lettura): albero a caricamento pigro del checkout di un
 * repository o del worktree di un task, con i badge git, e anteprima del file scelto. Lo stato
 * (cartelle aperte, selezione) si perde cambiando tab, come per la tab Git.
 */
export default function FileTab({ workspace, wide, setWidth }: FileTabProps) {
  const { views, view, select } = useFileViews(workspace);
  // Resta valido cambiando vista: e' una preferenza dell'utente, non della vista.
  const [showIgnored, setShowIgnored] = useState(false);

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      {views.length > 1 && <FileViewSelect views={views} value={view.id} onChange={select} />}
      <FileBrowser
        key={view.id}
        workspace={workspace}
        view={view}
        showIgnored={showIgnored}
        onShowIgnoredChange={setShowIgnored}
        wide={wide}
        setWidth={setWidth}
      />
    </div>
  );
}
