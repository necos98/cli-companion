import KanbanColumn from "./KanbanColumn";
import ProposalCard from "./ProposalCard";
import type { BoardView } from "../../lib/board";
import type { TaskAgents } from "../../lib/taskAgent";
import type { ProposalsToAccept } from "../../lib/taskViews";

interface Props {
  workspaceId: string;
  board: BoardView;
  agents: TaskAgents;
  /** Le proposte da mostrare e quanti task contengono. */
  toAccept: ProposalsToAccept;
  /** Un trascinamento è in corso: la colonna non accetta rilasci e si attenua. */
  dimmed: boolean;
  onBoard: (board: BoardView) => void;
}

/** "Da accettare": le proposte di task in attesa, una card ciascuna, da decidere sul posto. Senza proposte non c'è. */
export default function ProposalsColumn({ workspaceId, board, agents, toAccept, dimmed, onBoard }: Props) {
  if (toAccept.proposals.length === 0) return null;
  return (
    <KanbanColumn
      label="Da accettare"
      dotClass="bg-primary"
      count={toAccept.taskCount}
      accepting={false}
      dimmed={dimmed}
    >
      {toAccept.proposals.map((proposal) => (
        <ProposalCard
          key={proposal.id}
          workspaceId={workspaceId}
          proposal={proposal}
          board={board}
          agents={agents}
          onBoard={onBoard}
          compact
        />
      ))}
    </KanbanColumn>
  );
}
