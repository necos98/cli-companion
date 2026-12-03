import type { GitRef } from "../../bindings/GitRef";
import { shortBranchName } from "../../lib/gitInfo";
import { taskIdOfRef } from "../../lib/gitTaskLinks";
import { cn } from "@/lib/utils";

/** Chip mostrati per commit: gli altri riferimenti restano nel tooltip e in "+N". */
const MAX_VISIBLE_REFS = 2;

const CHIP =
  "inline-flex h-[15px] max-w-[9rem] flex-shrink-0 items-center rounded-full border px-1.5 font-mono text-[9.5px]";

function chipClass(ref: GitRef): string {
  if (ref.kind === "tag") return "border-status-attention/40 text-status-attention";
  if (taskIdOfRef(ref) !== null) return "border-status-running/40 text-status-running";
  if (ref.kind === "remote") return "border-border-strong text-faint";
  return ref.is_head ? "border-primary/50 text-primary" : "border-border-strong text-text-secondary";
}

/** I riferimenti da mostrare: branch, remoti e tag (HEAD e' gia' il branch evidenziato). */
const visibleRefs = (refs: readonly GitRef[]): GitRef[] => refs.filter((r) => r.kind !== "head");

interface RefChipsProps {
  refs: readonly GitRef[];
}

/** Chip dei riferimenti di un commit: i primi due, poi "+N". Il nome intero e' nel tooltip. */
export default function RefChips({ refs }: RefChipsProps) {
  const shown = visibleRefs(refs);
  if (shown.length === 0) return null;
  const hidden = shown.slice(MAX_VISIBLE_REFS);
  return (
    <>
      {shown.slice(0, MAX_VISIBLE_REFS).map((ref) => (
        <span key={`${ref.kind}:${ref.name}`} title={ref.name} className={cn(CHIP, chipClass(ref))}>
          <span className="truncate">{ref.kind === "branch" ? shortBranchName(ref.name) : ref.name}</span>
        </span>
      ))}
      {hidden.length > 0 && (
        <span title={hidden.map((r) => r.name).join(", ")} className={cn(CHIP, "border-border-strong text-faint")}>
          +{hidden.length}
        </span>
      )}
    </>
  );
}
