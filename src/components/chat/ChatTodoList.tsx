import type { ChatItem, TodoStatus } from "../../lib/tauri";
import { todoStatusLabel } from "../../lib/chatFormat";
import { cn } from "../../lib/utils";

type TodoItem = Extract<ChatItem, { kind: "todo" }>;

const BOX_STYLES: Record<TodoStatus, string> = {
  pending: "border-border-strong",
  "in-progress": "border-status-running bg-status-running/20",
  done: "border-status-finished bg-status-finished",
};

/** Elenco dei compiti dell'agente con il loro stato. */
export default function ChatTodoList({ item }: { item: TodoItem }) {
  return (
    <ul aria-label="Compiti dell'agente" className="flex max-w-[92%] flex-col gap-0.5 text-xs text-text-secondary">
      {item.items.map((entry, i) => (
        <li key={i} className="flex items-center gap-2">
          <span
            aria-hidden="true"
            className={cn("h-3 w-3 flex-none rounded-[3px] border-[1.5px]", BOX_STYLES[entry.status])}
          />
          <span className={cn(entry.status === "done" && "text-muted-foreground line-through")}>{entry.text}</span>
          <span className="sr-only">({todoStatusLabel(entry.status)})</span>
        </li>
      ))}
    </ul>
  );
}
