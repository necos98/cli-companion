import type { FilesGitState } from "../../bindings/FilesGitState";
import { GIT_BADGES } from "../../lib/fileGit";
import { cn } from "@/lib/utils";

/** Colore di ogni stato: gli stessi dei file di un commit (tab Git); conflitto e non tracciato hanno il loro. */
const STATE_CLASS: Record<FilesGitState, string> = {
  modified: "text-status-running",
  added: "text-status-finished",
  deleted: "text-destructive",
  renamed: "text-primary",
  untracked: "text-muted-foreground",
  conflict: "text-status-attention",
};

interface FileGitBadgeProps {
  state: FilesGitState;
  className?: string;
}

/** Sigla dello stato git di un file (M, A, D, R, ??, U), con la parola per gli screen reader. */
export default function FileGitBadge({ state, className }: FileGitBadgeProps) {
  const { letter, label } = GIT_BADGES[state];
  return (
    <span
      title={label}
      className={cn("flex-shrink-0 font-mono text-[10.5px] font-semibold", STATE_CLASS[state], className)}
    >
      <span aria-hidden="true">{letter}</span>
      <span className="sr-only">{label}</span>
    </span>
  );
}

/** Punto di una cartella che contiene modifiche, del colore dello stato piu' grave. */
export function FolderChangeDot({ state }: { state: FilesGitState }) {
  return (
    <span title="Contiene modifiche" className={cn("flex-shrink-0 text-[10px] leading-none", STATE_CLASS[state])}>
      <span aria-hidden="true">●</span>
      <span className="sr-only">contiene modifiche</span>
    </span>
  );
}
