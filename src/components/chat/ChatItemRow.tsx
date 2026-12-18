import { memo, useState } from "react";
import { Brain, ChevronDown, ChevronRight } from "lucide-react";
import { noticeLevelLabel, turnOutcomeLabel } from "../../lib/chatFormat";
import type { ChatBlock } from "../../lib/chatBlocks";
import type { ChatFeatures, ChatItem, NoticeLevel } from "../../lib/tauri";
import { cn } from "../../lib/utils";
import Markdown from "../tasks/Markdown";
import ChatActivity from "./ChatActivity";
import ChatFilesCard from "./ChatFilesCard";
import ChatPermissionCard from "./ChatPermissionCard";
import ChatQuestionCard from "./ChatQuestionCard";
import ChatTodoList from "./ChatTodoList";
import ChatUserMessage from "./ChatUserMessage";
import TruncatedNote from "./TruncatedNote";

const NOTICE_STYLES: Record<NoticeLevel, string> = {
  info: "text-faint",
  warn: "text-status-attention",
  error: "text-destructive",
};

interface Props {
  tabId: string;
  block: ChatBlock;
  features: ChatFeatures | null;
  onShowChanges?: () => void;
  onOpenFile?: (path: string) => void;
  onOpenTerminal?: () => void;
}

function Reasoning({ item }: { item: Extract<ChatItem, { kind: "reasoning" }> }) {
  const [open, setOpen] = useState(false);
  return (
    <div className="flex flex-col gap-1.5">
      <button
        type="button"
        aria-expanded={open}
        onClick={() => setOpen((v) => !v)}
        className="flex w-fit items-center gap-2 rounded text-[12.5px] text-faint hover:text-text-secondary focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring"
      >
        <Brain className="h-3.5 w-3.5" aria-hidden="true" />
        {item.streaming ? "Sta ragionando…" : "Ha ragionato"}
        {open ? (
          <ChevronDown className="h-3.5 w-3.5" aria-hidden="true" />
        ) : (
          <ChevronRight className="h-3.5 w-3.5" aria-hidden="true" />
        )}
      </button>
      {open && (
        <p className="m-0 ml-[7px] whitespace-pre-wrap break-words border-l border-border-strong pl-3.5 text-xs italic text-faint">
          {item.text}
          {item.truncated && <TruncatedNote />}
        </p>
      )}
    </div>
  );
}

function Row({ tabId, block, features, onShowChanges, onOpenFile, onOpenTerminal }: Props) {
  switch (block.kind) {
    case "user":
      return <ChatUserMessage item={block.item} />;
    case "assistant":
      return (
        <div className="max-w-[68ch] text-[13.5px] leading-[1.7] text-foreground">
          <Markdown source={block.item.text} />
          {block.item.truncated && <TruncatedNote />}
        </div>
      );
    case "reasoning":
      return <Reasoning item={block.item} />;
    case "activity":
      return <ChatActivity tools={block.tools} summary={block.summary} running={block.running} failed={block.failed} />;
    case "files":
      return (
        <ChatFilesCard
          files={block.files}
          added={block.added}
          removed={block.removed}
          onShowChanges={onShowChanges}
          onOpenFile={onOpenFile}
        />
      );
    case "todo":
      return <ChatTodoList item={block.item} />;
    case "permission":
      return <ChatPermissionCard tabId={tabId} item={block.item} features={features} onOpenTerminal={onOpenTerminal} />;
    case "question":
      return <ChatQuestionCard tabId={tabId} item={block.item} features={features} onOpenTerminal={onOpenTerminal} />;
    case "notice":
      return (
        <p className={cn("m-0 text-[12.5px]", NOTICE_STYLES[block.item.level])}>
          <span className="sr-only">{noticeLevelLabel(block.item.level)}: </span>
          {block.item.text}
        </p>
      );
    case "turn-end":
      return (
        <p
          className={cn(
            "m-0 text-[12.5px]",
            block.item.outcome === "failed" ? "text-destructive" : "text-status-attention",
          )}
        >
          {turnOutcomeLabel(block.item.outcome)}
        </p>
      );
  }
}

/** Stesso blocco = stesse voci (le voci della chat cambiano oggetto solo se cambiano). */
function sameBlock(a: ChatBlock, b: ChatBlock): boolean {
  if (a === b) return true;
  if (a.kind !== b.kind || a.key !== b.key) return false;
  if (a.kind === "activity" && b.kind === "activity") {
    return a.summary === b.summary && a.tools.length === b.tools.length && a.tools.every((t, i) => t === b.tools[i]);
  }
  if (a.kind === "files" && b.kind === "files") {
    return (
      a.added === b.added &&
      a.removed === b.removed &&
      a.files.length === b.files.length &&
      a.files.every(
        (f, i) => f.path === b.files[i].path && f.added === b.files[i].added && f.removed === b.files[i].removed,
      )
    );
  }
  return "item" in a && "item" in b && a.item === b.item;
}

/** Un blocco della chat. Memoizzato: si ridisegna solo se cambiano le sue voci. */
export default memo(
  Row,
  (prev, next) =>
    prev.tabId === next.tabId &&
    prev.features === next.features &&
    prev.onShowChanges === next.onShowChanges &&
    prev.onOpenFile === next.onOpenFile &&
    prev.onOpenTerminal === next.onOpenTerminal &&
    sameBlock(prev.block, next.block),
);
