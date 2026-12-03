import { workspaceUpdated } from "../../app/actions/workspaces";
import type { BoardView } from "../../lib/board";
import { needsYouKey } from "../../lib/needsYou";
import type { NeedsYouItem } from "../../lib/needsYou";
import type { BotImage } from "../../lib/bots";
import type { TaskAgents } from "../../lib/taskAgent";
import AttentionCard from "./AttentionCard";
import PanelFailedCard from "./PanelFailedCard";
import PanelSection from "./PanelSection";
import ProposalCard from "./ProposalCard";
import SettingsProposalCard from "./SettingsProposalCard";

interface NeedsYouSectionProps {
  workspaceId: string;
  board: BoardView;
  /** Voci da mostrare (`needsYou(board)`, calcolate dal pannello: servono anche al badge della tab). */
  items: readonly NeedsYouItem[];
  agents: TaskAgents;
  onBoard: (board: BoardView) => void;
  /** Riprova un task fallito. Rigetta con l'errore del comando. */
  onRetry: (taskId: string) => Promise<void>;
  onOpenManager: (taskId?: string) => void;
  onFocusTab: (tabId: string) => void;
  /** Nome e immagine del bot di un tab (se la funzione e' attiva). */
  botOf?: (tabId: string) => string | undefined;
  botImageOf?: (tabId: string) => BotImage | undefined;
}

/** Sezione "SERVE A TE" del pannello: proposte, domande, attenzione e falliti in un'unica lista. Assente se vuota. */
export default function NeedsYouSection({
  workspaceId,
  board,
  items,
  agents,
  onBoard,
  onRetry,
  onOpenManager,
  onFocusTab,
  botOf,
  botImageOf,
}: NeedsYouSectionProps) {
  if (items.length === 0) return null;

  const render = (item: NeedsYouItem) => {
    switch (item.kind) {
      case "proposal":
        return (
          <ProposalCard
            workspaceId={workspaceId}
            proposal={item.proposal}
            board={board}
            agents={agents}
            onBoard={onBoard}
            onOpenAll={() => onOpenManager()}
          />
        );
      case "settings":
        return (
          <SettingsProposalCard
            workspaceId={workspaceId}
            proposal={item.proposal}
            onBoard={onBoard}
            onWorkspace={workspaceUpdated}
          />
        );
      case "attention": {
        const { task } = item;
        return (
          <AttentionCard
            task={task}
            question={item.question}
            bot={task.session ? botOf?.(task.session) : undefined}
            botImage={task.session ? botImageOf?.(task.session) : undefined}
            onGo={() => (task.session ? onFocusTab(task.session) : onOpenManager(task.id))}
          />
        );
      }
      case "failed":
        return (
          <PanelFailedCard
            task={item.task}
            reason={item.reason}
            blocking={item.blocking}
            onRetry={onRetry}
            onOpen={onOpenManager}
          />
        );
    }
  };

  return (
    <PanelSection title="SERVE A TE" sectionKey="needs-you" count={items.length}>
      <ul className="flex min-w-0 flex-col gap-2">
        {items.map((item) => (
          <li
            key={needsYouKey(item)}
            data-section={item.kind === "proposal" || item.kind === "settings" ? "proposals" : undefined}
            className="min-w-0"
          >
            {render(item)}
          </li>
        ))}
      </ul>
    </PanelSection>
  );
}
