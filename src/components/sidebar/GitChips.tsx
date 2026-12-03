import { memo, useMemo } from "react";
import { cn } from "../../lib/utils";
import { NOT_A_REPO_TEXT, gitLine } from "../../lib/gitInfo";
import type { GitChipKind } from "../../lib/gitInfo";
import { useStore } from "../../hooks/useStore";
import { gitStatusOf, gitStore, openPullRequestsOf } from "../../stores/git";

const CHIP_BASE =
  "inline-flex h-[18px] max-w-full items-center rounded-[5px] border px-[5px] text-[10.5px] leading-none";

const CHIP_COLOR: Record<GitChipKind, string> = {
  branch: "min-w-0 overflow-hidden border-border-strong bg-surface text-text-secondary font-mono",
  sync: "border-primary/40 bg-surface font-mono text-primary",
  dirty: "border-status-running/40 bg-surface text-status-running",
  pr: "border-status-finished/40 bg-surface text-status-finished",
};

interface Props {
  workspaceId: string;
  /** Riga chiusa: solo il branch e il pallino delle modifiche. */
  compact: boolean;
}

/**
 * Stato Git del workspace sotto il suo percorso. Una cartella senza git lo
 * dice in grigio (come nel mockup: senza, l'assenza dei chip sembrerebbe un
 * caricamento fermo). Con `gh` non disponibile non c'è il chip delle PR e nessun errore.
 */
function GitChips({ workspaceId, compact }: Props) {
  const status = useStore(gitStore, (s) => gitStatusOf(s, workspaceId));
  const openPrs = useStore(gitStore, (s) => openPullRequestsOf(s, workspaceId));
  const line = useMemo(() => gitLine(status, openPrs, compact), [status, openPrs, compact]);

  if (!line) return null;
  if (line.kind === "not-a-repo") {
    return <p className="pl-9 text-[10.5px] text-faint">{NOT_A_REPO_TEXT}</p>;
  }
  if (line.chips.length === 0) return null;
  return (
    <ul className="m-0 flex list-none flex-wrap items-center gap-[5px] p-0 pl-9">
      {line.chips.map((chip) => (
        <li
          key={chip.kind}
          title={chip.title}
          className={cn(CHIP_BASE, CHIP_COLOR[chip.kind], chip.kind === "branch" && "min-w-0")}
        >
          <span aria-hidden="true" className={cn(chip.kind === "branch" && "truncate")}>
            {chip.text}
          </span>
          <span className="sr-only">{chip.screenReader}</span>
        </li>
      ))}
    </ul>
  );
}

export default memo(GitChips);
