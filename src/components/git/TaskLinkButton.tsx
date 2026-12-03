import { ExternalLink } from "lucide-react";
import { cn } from "@/lib/utils";

interface TaskLinkButtonProps {
  /** Titolo del task, se il task esiste ancora; altrimenti si mostra solo l'id. */
  title: string | null;
  taskId: string;
  onOpen: (taskId: string) => void;
  className?: string;
}

/** Rimando al task nel Tasks Manager ("task Titolo ↗"). */
export default function TaskLinkButton({ title, taskId, onOpen, className }: TaskLinkButtonProps) {
  return (
    <button
      type="button"
      onClick={() => onOpen(taskId)}
      title={`Apri il task nel Tasks Manager${title ? `: ${title}` : ""}`}
      className={cn(
        "inline-flex h-[18px] min-w-0 max-w-full items-center gap-1 rounded-full border border-status-running/40 bg-surface px-2 text-[10.5px] text-status-running transition-colors hover:bg-surface-2 focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring",
        className,
      )}
    >
      <span className="truncate">task {title ?? taskId}</span>
      <ExternalLink className="h-2.5 w-2.5 flex-shrink-0" aria-hidden="true" />
    </button>
  );
}
