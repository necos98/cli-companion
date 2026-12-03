import type { FilesRoot } from "../../bindings/FilesRoot";
import FileActions from "./FileActions";

interface FolderBarProps {
  workspaceId: string;
  root: FilesRoot;
  relPath: string;
  nativePath: string;
}

/** Sotto l'albero, per la cartella attiva: il suo percorso e le azioni che hanno senso su una cartella. */
export default function FolderBar({ workspaceId, root, relPath, nativePath }: FolderBarProps) {
  return (
    <div className="flex flex-shrink-0 items-center gap-1 border-t px-2 py-0.5">
      <span title={relPath} className="min-w-0 flex-1 truncate font-mono text-[10.5px] text-muted-foreground">
        {relPath}/
      </span>
      <FileActions workspaceId={workspaceId} root={root} relPath={relPath} nativePath={nativePath} canOpen={false} />
    </div>
  );
}
