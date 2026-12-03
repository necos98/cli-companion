import type { BoardView, TaskSpec } from "../../lib/board";
import { dependencyLabels, dependsOnText } from "../../lib/taskPanel";
import { proposalAgentLabel } from "../../lib/taskAgent";
import type { TaskAgents } from "../../lib/taskAgent";
import BotBadge from "./BotBadge";

interface ProposalSpecMetaProps {
  spec: TaskSpec;
  board: BoardView;
  agents: TaskAgents;
  /** Gli altri task della stessa proposta: i titoli delle dipendenze interne. */
  siblings: TaskSpec[];
}

/** "Bot · Dipende da A, B · agente · modello" (le parti assenti si omettono). */
export default function ProposalSpecMeta({ spec, board, agents, siblings }: ProposalSpecMetaProps) {
  const deps = dependsOnText(dependencyLabels(spec.depends_on, board.tasks, siblings));
  const rest = [proposalAgentLabel(agents, spec.agent), spec.model].filter(Boolean).join(" · ");
  if (!deps && !rest && !spec.bot) return null;
  return (
    <div className="flex min-w-0 flex-wrap items-center gap-x-1.5 gap-y-1 text-[11px] text-muted-foreground">
      <BotBadge bots={agents.bots} id={spec.bot} />
      {deps && <span className="break-words text-text-secondary">{deps}</span>}
      {deps && rest && " · "}
      {rest}
    </div>
  );
}
