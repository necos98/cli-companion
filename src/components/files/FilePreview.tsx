import { FileQuestion, FileWarning } from "lucide-react";
import type { FilesContent } from "../../bindings/FilesContent";
import type { FilesGitState } from "../../bindings/FilesGitState";
import type { FilesRoot } from "../../bindings/FilesRoot";
import { modifiedByAgent } from "../../lib/fileGit";
import { breadcrumbSegments } from "../../lib/filePaths";
import { formatSize } from "../../lib/hubAttachments";
import GitNotice, { GitLoading } from "../git/GitNotice";
import type { Loaded } from "../git/useLoaded";
import FileActions from "./FileActions";
import FileCodeView from "./FileCodeView";
import FileGitBadge from "./FileGitBadge";
import { useFileContent } from "./useFileContent";

/** Contenuto del file: il testo, oppure il motivo per cui non c'e' (caricamento, errore, binario, troppo grande, vuoto). */
function PreviewBody({ content }: { content: Loaded<FilesContent> }) {
  if (content.status === "loading") return <GitLoading label="Caricamento del file…" />;
  if (content.status === "error") {
    return <GitNotice error icon={FileWarning} title="Impossibile leggere il file" detail={content.message} />;
  }
  const { text, binary, too_large, size } = content.data;
  if (binary) {
    return (
      <GitNotice
        icon={FileQuestion}
        title="File binario"
        detail={`Nessuna anteprima per un file binario (${formatSize(size)}).`}
      />
    );
  }
  if (too_large || text === null) {
    return (
      <GitNotice
        icon={FileQuestion}
        title="File troppo grande"
        detail={`Il file pesa ${formatSize(size)}: troppo per l'anteprima.`}
      />
    );
  }
  if (text === "") return <GitNotice icon={FileQuestion} title="File vuoto" />;
  return <FileCodeView text={text} />;
}

interface FilePreviewProps {
  workspaceId: string;
  root: FilesRoot;
  relPath: string;
  reloadKey: number;
  /** Percorso assoluto nativo del file (quello che si copia). */
  nativePath: string;
  gitState: FilesGitState | null;
}

/**
 * Anteprima di sola lettura di un file (a destra, nel pannello largo): percorso a briciole con
 * lo stato git, il badge "modificato dall'agente" nel worktree di un task, le azioni sul file e
 * il testo con i numeri di riga. Da usare con `key={relPath}`: cambiando file riparte da zero.
 */
export default function FilePreview({ nativePath, gitState, reloadKey, ...target }: FilePreviewProps) {
  const content = useFileContent(target.workspaceId, target.root, target.relPath, reloadKey);
  const crumbs = breadcrumbSegments(target.relPath);
  const name = crumbs[crumbs.length - 1]?.name ?? target.relPath;
  const folder = crumbs.slice(0, -1).map((c) => `${c.name}/`);

  return (
    <div role="region" aria-label="Anteprima del file" className="flex min-h-0 min-w-0 flex-1 flex-col">
      <div className="flex flex-shrink-0 items-center gap-1.5 border-b px-2.5 py-1.5">
        <nav
          aria-label="Percorso del file"
          title={target.relPath}
          className="min-w-0 flex-1 truncate font-mono text-xs"
        >
          <span className="text-muted-foreground">{folder.join("")}</span>
          <b className="font-semibold text-foreground">{name}</b>
        </nav>
        {gitState && <FileGitBadge state={gitState} />}
        {modifiedByAgent(target.root, gitState) && (
          <span className="flex-shrink-0 rounded-full border border-border-strong bg-surface px-2 py-px text-[10.5px] text-text-secondary">
            modificato dall'agente
          </span>
        )}
        <FileActions
          workspaceId={target.workspaceId}
          root={target.root}
          relPath={target.relPath}
          nativePath={nativePath}
          openable={content.status === "ready" && content.data.openable}
        />
      </div>
      <PreviewBody content={content} />
    </div>
  );
}
