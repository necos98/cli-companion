import { cn } from "../lib/utils";
import { shortBranchName } from "../lib/gitInfo";
import type { BranchLabel } from "../lib/gitInfo";

interface Props {
  branch: BranchLabel;
  /** Toglie il prefisso `task/` (liste strette); il nome intero resta nel tooltip. */
  short?: boolean;
  className?: string;
}

/** Branch di un terminale: `⎇ nome`, troncato, con il nome completo nel tooltip. */
export default function BranchChip({ branch, short = false, className }: Props) {
  const shown = short ? shortBranchName(branch.name) : branch.name;
  return (
    <span
      title={`${branch.title}\n${branch.name}`}
      className={cn("min-w-0 flex-shrink truncate whitespace-nowrap font-mono text-[10px] text-faint", className)}
    >
      <span aria-hidden="true">⎇ {shown}</span>
      <span className="sr-only">Branch {branch.name}</span>
    </span>
  );
}
