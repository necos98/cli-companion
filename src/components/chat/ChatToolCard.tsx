import { useState } from "react";
import { ChevronRight } from "lucide-react";
import { diffLineKind, diffsStats, toolStatusLabel } from "../../lib/chatFormat";
import type { DiffLineKind } from "../../lib/chatFormat";
import type { ChatItem, FileDiff, ToolStatus } from "../../lib/tauri";
import { cn } from "../../lib/utils";
import TruncatedNote from "./TruncatedNote";

type ToolItem = Extract<ChatItem, { kind: "tool" }>;

const STATUS_STYLES: Record<ToolStatus, string> = {
  pending: "text-muted-foreground",
  running: "text-status-running",
  done: "text-status-finished",
  error: "text-destructive",
};

const DIFF_STYLES: Record<DiffLineKind, string> = {
  add: "text-status-finished",
  del: "text-destructive",
  hunk: "text-primary",
  meta: "text-faint",
  ctx: "text-text-secondary",
};

const CODE = "overflow-x-auto border-t border-border bg-base px-2.5 py-2 font-mono text-[11.5px] leading-relaxed";

function Diff({ diff }: { diff: FileDiff }) {
  return (
    <div>
      <p className="border-t border-border px-2.5 pt-1.5 font-mono text-[11px] text-muted-foreground">{diff.path}</p>
      <pre className={CODE}>
        {diff.patch.split("\n").map((line, i) => (
          <span key={i} className={cn("block whitespace-pre", DIFF_STYLES[diffLineKind(line)])}>
            {line || " "}
          </span>
        ))}
      </pre>
      {diff.truncated && <TruncatedNote />}
    </div>
  );
}

/** Chiamata di uno strumento: scheda a scomparsa con input, output e diff colorati. */
export default function ChatToolCard({ item }: { item: ToolItem }) {
  const [open, setOpen] = useState(false);
  const stats = diffsStats(item.diffs);
  return (
    <div className="max-w-[92%] overflow-hidden rounded-lg border border-border-strong bg-pane-header text-xs">
      <button
        type="button"
        aria-expanded={open}
        onClick={() => setOpen((v) => !v)}
        className="flex w-full items-center gap-2 px-2.5 py-1.5 text-left text-text-secondary hover:bg-surface-2 focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring"
      >
        <ChevronRight
          className={cn("h-3 w-3 flex-none transition-transform", open && "rotate-90")}
          aria-hidden="true"
        />
        <span className="font-semibold text-primary">{item.name}</span>
        {item.title && <span className="min-w-0 truncate">{item.title}</span>}
        {stats && (
          <span className="flex-none font-mono">
            <span className="text-status-finished">+{stats.added}</span>{" "}
            <span className="text-destructive">−{stats.removed}</span>
          </span>
        )}
        <span className={cn("ml-auto flex-none text-[11px]", STATUS_STYLES[item.status])}>
          {toolStatusLabel(item.status)}
        </span>
      </button>
      {open && (
        <>
          {item.input !== "" && <pre className={cn(CODE, "whitespace-pre-wrap break-words")}>{item.input}</pre>}
          {item.output && <pre className={cn(CODE, "whitespace-pre-wrap break-words")}>{item.output}</pre>}
          {item.diffs.map((diff, i) => (
            <Diff key={`${diff.path}:${i}`} diff={diff} />
          ))}
          {item.truncated && <TruncatedNote />}
        </>
      )}
    </div>
  );
}
