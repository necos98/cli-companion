import { memo } from "react";
import { noticeLevelLabel, turnOutcomeLabel, usageLabel } from "../../lib/chatFormat";
import type { ChatFeatures, ChatItem, NoticeLevel, TurnOutcome } from "../../lib/tauri";
import { cn } from "../../lib/utils";
import Markdown from "../tasks/Markdown";
import ChatPermissionCard from "./ChatPermissionCard";
import ChatQuestionCard from "./ChatQuestionCard";
import ChatTodoList from "./ChatTodoList";
import ChatToolCard from "./ChatToolCard";
import TruncatedNote from "./TruncatedNote";

const NOTICE_STYLES: Record<NoticeLevel, string> = {
  info: "border-border-strong text-muted-foreground",
  warn: "border-status-attention/50 text-status-attention",
  error: "border-destructive/50 text-destructive",
};

const OUTCOME_STYLES: Record<TurnOutcome, string> = {
  ok: "text-faint",
  interrupted: "text-status-attention",
  failed: "text-destructive",
};

interface Props {
  tabId: string;
  item: ChatItem;
  features: ChatFeatures | null;
}

function Row({ tabId, item, features }: Props) {
  switch (item.kind) {
    case "user":
      return (
        <div className="max-w-[70%] self-end whitespace-pre-wrap break-words rounded-[12px_12px_3px_12px] border border-primary/30 bg-primary/10 px-3 py-2 text-sm">
          {item.text}
          {item.truncated && <TruncatedNote />}
        </div>
      );
    case "assistant":
      return (
        <div className="max-w-[92%] text-sm text-text-secondary">
          <Markdown source={item.text} />
          {item.truncated && <TruncatedNote />}
        </div>
      );
    case "reasoning":
      return (
        <details className="max-w-[92%] text-xs text-muted-foreground">
          <summary className="cursor-pointer select-none rounded hover:text-foreground focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring">
            {item.streaming ? "Ragionamento in corso…" : "Ragionamento"}
          </summary>
          <p className="mt-1 whitespace-pre-wrap break-words italic">{item.text}</p>
          {item.truncated && <TruncatedNote />}
        </details>
      );
    case "tool":
      return <ChatToolCard item={item} />;
    case "permission":
      return <ChatPermissionCard tabId={tabId} item={item} features={features} />;
    case "question":
      return <ChatQuestionCard item={item} />;
    case "todo":
      return <ChatTodoList item={item} />;
    case "notice":
      return (
        <p className={cn("rounded-md border px-2.5 py-1.5 text-xs", NOTICE_STYLES[item.level])}>
          <span className="sr-only">{noticeLevelLabel(item.level)}: </span>
          {item.text}
        </p>
      );
    case "turn-end":
      return (
        <p className={cn("border-t pt-1.5 text-center text-[11px]", OUTCOME_STYLES[item.outcome])}>
          {turnOutcomeLabel(item.outcome)}
          {item.usage && ` · ${usageLabel(item.usage)}`}
        </p>
      );
  }
}

/** Una voce della chat. Memoizzata: si ridisegna solo se cambia la sua voce (nuovo oggetto). */
export default memo(Row);
