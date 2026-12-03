import { useCallback, useMemo, useState } from "react";
import { FileText, SearchX } from "lucide-react";
import type { Workspace } from "../../lib/tauri";
import { stateOf } from "../../lib/fileGit";
import { joinNativePath } from "../../lib/filePaths";
import { buildRows, isDir, isEntryRow, ROOT_DIR } from "../../lib/fileTree";
import type { EntryRow } from "../../lib/fileTree";
import type { TreeKeyAction } from "../../lib/fileTreeNav";
import type { FileView } from "../../lib/fileViews";
import type { PanelWidthMode } from "../../lib/taskPanelView";
import { cn } from "@/lib/utils";
import GitNotice, { GitLoading } from "../git/GitNotice";
import FilePreview from "./FilePreview";
import FileToolbar from "./FileToolbar";
import FileTree from "./FileTree";
import FolderBar from "./FolderBar";
import { useFileGitStatus } from "./useFileGitStatus";
import { useFileTree } from "./useFileTree";

/** Larghezza della colonna dell'albero quando a destra c'e' l'anteprima (come la lista della tab Git). */
const LIST_COLUMN = "w-[260px] flex-shrink-0 border-r";

interface FileBrowserProps {
  workspace: Workspace;
  view: FileView;
  showIgnored: boolean;
  onShowIgnoredChange: (show: boolean) => void;
  /** Il pannello e' in modalita' larga: a destra compare l'anteprima. */
  wide: boolean;
  setWidth: (mode: PanelWidthMode) => void;
}

/**
 * Albero e anteprima di una vista. Da usare con `key={view.id}`: cambiando vista cartelle aperte,
 * filtro, selezione e anteprima ripartono da zero e tutto si rilegge.
 */
export default function FileBrowser({
  workspace,
  view,
  showIgnored,
  onShowIgnoredChange,
  wide,
  setWidth,
}: FileBrowserProps) {
  const workspaceId = workspace.id;
  // La `key` e' `view.id`: per tutta la vita del componente la radice e' la stessa. Tenerne una copia
  // evita che i dati si rileggano ogni volta che la board aggiorna l'oggetto della vista.
  const [root] = useState(view.root);
  const [reloadKey, setReloadKey] = useState(0);
  const [query, setQuery] = useState("");
  const [selectedPath, setSelectedPath] = useState<string | null>(null);
  const [activePath, setActivePath] = useState<string | null>(null);

  const tree = useFileTree(workspaceId, root, showIgnored, reloadKey);
  const git = useFileGitStatus(workspaceId, root, reloadKey);
  const rows = useMemo(() => buildRows(tree.dirs, tree.expanded, query), [tree.dirs, tree.expanded, query]);
  const activeFolder = useMemo(
    () => rows.find((r): r is EntryRow => isEntryRow(r) && r.path === activePath && isDir(r.entry)),
    [rows, activePath],
  );

  const refresh = useCallback(() => setReloadKey((n) => n + 1), []);
  const nativePathOf = (relPath: string) => joinNativePath(workspace.kind, view.rootPath, relPath);

  const openFile = (path: string) => {
    setSelectedPath(path);
    setWidth("wide");
  };

  const toggle = (row: EntryRow) => (row.expanded ? tree.collapse(row.path) : tree.expand(row.path));

  const pick = (row: EntryRow) => {
    setActivePath(row.path);
    if (isDir(row.entry)) toggle(row);
    else openFile(row.path);
  };

  const applyKey = (action: TreeKeyAction) => {
    if (action.type === "expand") tree.expand(action.path);
    else if (action.type === "collapse") tree.collapse(action.path);
    else if (action.type === "open") openFile(action.path);
    setActivePath(action.path);
  };

  const rootState = tree.dirs.get(ROOT_DIR);
  let body;
  if (rootState?.status === "error") {
    body = (
      <GitNotice
        error
        title="Impossibile leggere la cartella"
        detail={rootState.message}
        action={{ label: "Riprova", onClick: refresh }}
      />
    );
  } else if (rootState === undefined || rootState.status === "loading") {
    body = <GitLoading label="Caricamento dei file…" />;
  } else if (rows.length === 0 && query.trim() !== "") {
    body = (
      <GitNotice
        icon={SearchX}
        title="Nessun file corrisponde"
        detail="Il filtro guarda solo i file già caricati: apri le cartelle per cercarvi dentro."
      />
    );
  } else {
    body = (
      <FileTree
        rows={rows}
        activePath={activePath}
        selectedPath={selectedPath}
        git={git.index}
        onPick={pick}
        onKeyAction={applyKey}
      />
    );
  }

  return (
    <div className="flex min-h-0 flex-1">
      <div className={cn("flex min-h-0 min-w-0 flex-col", wide ? LIST_COLUMN : "flex-1")}>
        <FileToolbar
          query={query}
          onQueryChange={setQuery}
          showIgnored={showIgnored}
          onShowIgnoredChange={onShowIgnoredChange}
          onRefresh={refresh}
        />
        {git.truncated && (
          <p role="note" className="px-2 py-1 text-[11px] text-status-running">
            Stato git parziale: i file modificati sono troppi per mostrarli tutti.
          </p>
        )}
        {body}
        {activeFolder && (
          <FolderBar
            workspaceId={workspaceId}
            root={root}
            relPath={activeFolder.path}
            nativePath={nativePathOf(activeFolder.path)}
          />
        )}
      </div>
      {wide &&
        (selectedPath === null ? (
          <div className="flex min-w-0 flex-1 items-center justify-center">
            <GitNotice
              icon={FileText}
              title="Nessun file scelto"
              detail="Scegli un file dall'albero per vederne il contenuto, in sola lettura."
            />
          </div>
        ) : (
          <FilePreview
            key={selectedPath}
            workspaceId={workspaceId}
            root={root}
            relPath={selectedPath}
            reloadKey={reloadKey}
            nativePath={nativePathOf(selectedPath)}
            gitState={stateOf(git.index, selectedPath)}
          />
        ))}
    </div>
  );
}
