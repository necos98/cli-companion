import { useMemo } from "react";
import { useStore } from "../../hooks/useStore";
import { hasAnswerablePermission } from "../../lib/chatFormat";
import { answerableQuestion, questionAnnouncement, workerAnnouncement, workerQuestion } from "../../lib/chatQuestions";
import type { AskingTask } from "../../lib/chatQuestions";
import type { ChatFeatures, ChatItem } from "../../lib/tauri";
import { boardsStore } from "../../stores/boards";

export interface ChatQuestions {
  /** Nella conversazione c'è una scheda (permesso o domanda) a cui rispondere. */
  answerHere: boolean;
  /** Una domanda, dell'agente o del suo worker, aspetta una risposta da dare qui: intanto non si scrive altro. */
  awaitingReply: boolean;
  /** Cosa annunciare ai lettori di schermo. */
  announcement: string | null;
  /** Il task del worker del tab, se ha una domanda in sospeso. */
  asking: AskingTask | null;
}

/** Ciò che la chat del tab aspetta dall'utente e a cui si risponde senza il terminale. */
export function useChatQuestions(
  tabId: string,
  workspaceId: string | null | undefined,
  items: Readonly<Record<string, ChatItem>>,
  features: ChatFeatures | null,
): ChatQuestions {
  const tasks = useStore(boardsStore, (s) => (workspaceId ? s.boards[workspaceId]?.tasks : undefined));
  return useMemo(() => {
    const all = Object.values(items);
    const open = answerableQuestion(all, features);
    const asking = workerQuestion(tasks ?? [], tabId);
    return {
      answerHere: open !== null || hasAnswerablePermission(all, features),
      awaitingReply: open !== null || asking !== null,
      announcement: open ? questionAnnouncement(open.request) : asking && workerAnnouncement(asking.question),
      asking,
    };
  }, [items, features, tasks, tabId]);
}
