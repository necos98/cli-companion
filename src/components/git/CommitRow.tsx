import { memo } from "react";
import type { AgentBot } from "../../bindings/AgentBot";
import type { GitCommit } from "../../bindings/GitCommit";
import { formatRelative } from "../../lib/board";
import type { Task } from "../../lib/board";
import type { GraphRow } from "../../lib/gitGraph";
import { botById, botName } from "../../lib/taskBot";
import { cn } from "@/lib/utils";
import BotAvatar from "../BotAvatar";
import CommitGraph, { COMMIT_ROW_HEIGHT } from "./CommitGraph";
import RefChips from "./RefChips";

const BOT_AVATAR_SIZE = 13;

interface CommitRowProps {
  commit: GitCommit;
  /** Posizione nella lista (da 0): serve alla geometria e a `aria-posinset`. */
  index: number;
  total: number;
  /** Id dell'elemento, per `aria-activedescendant` della lista. */
  domId: string;
  /** Riga del grafo; `null` senza grafo (ricerca attiva: le righe nascoste lo spezzerebbero). */
  graph: GraphRow | null;
  graphLanes: number;
  selected: boolean;
  active: boolean;
  /** Task che ha prodotto il commit, se il commit sta su un branch `task/*`. */
  task: Task | undefined;
  bots: readonly AgentBot[];
  now: number;
  onPick: (index: number) => void;
}

/** Autore del commit: il bot del task (avatar e nome) se c'e', altrimenti la persona. */
function Author({ commit, task, bots }: Pick<CommitRowProps, "commit" | "task" | "bots">) {
  const bot = task ? botName(bots, task.bot) : null;
  if (!bot) return <span className="truncate">{commit.author_name}</span>;
  return (
    <span className="inline-flex min-w-0 items-center gap-1" title={`Bot: ${bot}`}>
      <BotAvatar name={bot} size={BOT_AVATAR_SIZE} image={botById(bots, task?.bot)?.image ?? undefined} />
      <span className="truncate">{bot}</span>
    </span>
  );
}

/**
 * Una riga della storia: grafo, oggetto, autore (o bot), tempo e riferimenti. Posizionata in modo
 * assoluto dalla lista virtualizzata; si ridisegna solo se cambia qualcosa che la riguarda.
 */
function CommitRow({
  commit,
  index,
  total,
  domId,
  graph,
  graphLanes,
  selected,
  active,
  task,
  bots,
  now,
  onPick,
}: CommitRowProps) {
  return (
    <div
      id={domId}
      role="option"
      aria-selected={selected}
      aria-posinset={index + 1}
      aria-setsize={total}
      onClick={() => onPick(index)}
      title={`${commit.subject}\n${commit.short}`}
      style={{ top: index * COMMIT_ROW_HEIGHT, height: COMMIT_ROW_HEIGHT }}
      className={cn(
        "absolute inset-x-0 flex cursor-pointer items-center pr-2 hover:bg-surface-2",
        selected && "bg-surface-2",
        active && "outline outline-1 -outline-offset-1 outline-ring",
      )}
    >
      {graph && <CommitGraph row={graph} lanes={graphLanes} merge={commit.parents.length > 1} />}
      <div className={cn("flex min-w-0 flex-1 flex-col justify-center gap-0.5", !graph && "pl-2")}>
        <span className="truncate text-xs text-foreground">{commit.subject}</span>
        <span className="flex min-w-0 items-center gap-1.5 text-[10.5px] text-muted-foreground">
          <Author commit={commit} task={task} bots={bots} />
          <span className="flex-shrink-0">· {formatRelative(commit.date, now)}</span>
          <RefChips refs={commit.refs} />
        </span>
      </div>
    </div>
  );
}

export default memo(CommitRow);
