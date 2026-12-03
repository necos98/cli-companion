import { useCallback, useState } from "react";
import { FileText } from "lucide-react";
import type { AgentBot } from "../../bindings/AgentBot";
import type { GitCommit } from "../../bindings/GitCommit";
import type { GitCommitDetail } from "../../bindings/GitCommitDetail";
import type { GitFileChange } from "../../bindings/GitFileChange";
import type { Task } from "../../lib/board";
import { formatCommitDate } from "../../lib/gitLogPages";
import { api } from "../../lib/tauri";
import BotBadge from "../tasks/BotBadge";
import CopyHashButton from "./CopyHashButton";
import DiffView from "./DiffView";
import FileChanges from "./FileChanges";
import GitNotice, { GitLoading } from "./GitNotice";
import TaskLinkButton from "./TaskLinkButton";
import { useLoaded } from "./useLoaded";

const CHIP =
  "inline-flex h-[18px] max-w-full items-center rounded-full border border-border-strong bg-surface px-2 text-[10.5px] text-text-secondary";
const SECTION_TITLE = "px-1 pb-1 text-[11px] font-medium tracking-[0.08em] text-muted-foreground";

interface FileDiffProps {
  workspaceId: string;
  repo: string;
  hash: string;
  file: GitFileChange;
}

/** Diff del file scelto; un file binario non ha un diff da leggere (e non lo si chiede). */
function FileDiff(props: FileDiffProps) {
  if (props.file.binary) {
    return <p className="px-1 py-2 text-[11px] text-muted-foreground">File binario: nessun diff da mostrare.</p>;
  }
  return <TextFileDiff {...props} />;
}

function TextFileDiff({ workspaceId, repo, hash, file }: FileDiffProps) {
  const load = useCallback(
    () => api.gitFileDiff(workspaceId, repo, hash, file.path, file.old_path),
    [workspaceId, repo, hash, file.path, file.old_path],
  );
  const diff = useLoaded("diff del file", load);
  if (diff.status === "loading") return <GitLoading label="Caricamento del diff…" />;
  if (diff.status === "error") return <GitNotice error title="Impossibile leggere il diff" detail={diff.message} />;
  return <DiffView diff={diff.data.diff} truncated={diff.data.truncated} />;
}

interface FilesAndDiffProps {
  workspaceId: string;
  repo: string;
  hash: string;
  detail: GitCommitDetail;
}

/** File cambiati del commit e il diff di quello scelto (il primo, all'inizio). */
function FilesAndDiff({ workspaceId, repo, hash, detail }: FilesAndDiffProps) {
  const [chosen, setChosen] = useState<string | null>(null);
  const selected = detail.files.find((f) => f.path === chosen) ?? detail.files[0];

  if (!selected) {
    return (
      <p className="px-1 text-[11px] text-muted-foreground">
        Nessun file cambiato (un merge senza modifiche proprie, o un commit vuoto).
      </p>
    );
  }
  return (
    <>
      <section className="flex min-w-0 flex-col">
        <h3 className={SECTION_TITLE}>
          FILE CAMBIATI <span className="font-mono">{detail.files.length}</span>
        </h3>
        <FileChanges files={detail.files} selectedPath={selected.path} onSelect={setChosen} />
        {detail.files_truncated && (
          <p role="note" className="px-1 pt-1 text-[11px] text-status-running">
            Elenco troncato: i file sono troppi per mostrarli tutti.
          </p>
        )}
      </section>
      <section className="flex min-w-0 flex-col">
        <h3 className={`${SECTION_TITLE} truncate font-mono`} title={selected.path}>
          {selected.path}
        </h3>
        <FileDiff workspaceId={workspaceId} repo={repo} hash={hash} file={selected} />
      </section>
    </>
  );
}

interface CommitDetailProps {
  workspaceId: string;
  repo: string;
  commit: GitCommit;
  /** Id del task del branch `task/*` su cui sta il commit. */
  taskId: string | null;
  /** Quel task, se esiste ancora nella coda. */
  task: Task | undefined;
  bots: readonly AgentBot[];
  onOpenManager: (taskId: string) => void;
}

/**
 * Dettaglio di un commit (a destra, nel pannello largo): messaggio completo, hash copiabile, bot e
 * task collegato, data, file cambiati con le righe e il diff del file scelto. Da usare con
 * `key={commit.hash}`: cambiando commit riparte da zero.
 */
export default function CommitDetail({
  workspaceId,
  repo,
  commit,
  taskId,
  task,
  bots,
  onOpenManager,
}: CommitDetailProps) {
  const [attempt, setAttempt] = useState(0);
  // `attempt` non entra nella chiamata: cambiare `load` e' cio' che fa ripartire la lettura.
  const load = useCallback(
    () => api.gitCommitDetail(workspaceId, repo, commit.hash),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [workspaceId, repo, commit.hash, attempt],
  );
  const detail = useLoaded("dettaglio del commit", load);
  const date = formatCommitDate(commit.date);

  return (
    <div
      className="flex min-h-0 min-w-0 flex-1 flex-col gap-2.5 overflow-y-auto p-2.5"
      aria-label="Dettaglio del commit"
      role="region"
    >
      <h2 className="m-0 break-words text-[13px] font-semibold text-foreground">{commit.subject}</h2>
      <div className="flex flex-wrap gap-1.5">
        <CopyHashButton hash={commit.hash} short={commit.short} />
        {task?.bot && <BotBadge bots={bots} id={task.bot} className="text-[10.5px]" />}
        <span className={CHIP} title={commit.author_email}>
          <span className="truncate">{commit.author_name}</span>
        </span>
        {date && <span className={CHIP}>{date}</span>}
        {taskId !== null && <TaskLinkButton title={task?.title ?? null} taskId={taskId} onOpen={onOpenManager} />}
      </div>

      {detail.status === "loading" && <GitLoading label="Caricamento del commit…" />}
      {detail.status === "error" && (
        <GitNotice
          error
          icon={FileText}
          title="Impossibile leggere il commit"
          detail={detail.message}
          action={{ label: "Riprova", onClick: () => setAttempt((n) => n + 1) }}
        />
      )}
      {detail.status === "ready" && (
        <>
          {detail.data.body.trim() !== "" && (
            <pre className="m-0 whitespace-pre-wrap break-words font-sans text-[11px] leading-[1.5] text-text-secondary">
              {detail.data.body.trim()}
            </pre>
          )}
          <FilesAndDiff workspaceId={workspaceId} repo={repo} hash={commit.hash} detail={detail.data} />
        </>
      )}
    </div>
  );
}
