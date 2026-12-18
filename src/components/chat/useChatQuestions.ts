import { useEffect, useMemo, useRef } from "react";
import { useStore } from "../../hooks/useStore";
import { hasAnswerablePermission } from "../../lib/chatFormat";
import {
  answerableQuestion,
  hasTerminalQuestion,
  questionAnnouncement,
  workerAnnouncement,
  workerQuestion,
} from "../../lib/chatQuestions";
import type { AskingTask } from "../../lib/chatQuestions";
import type { ChatViewState } from "../../lib/chatState";
import type { ChatFeatures } from "../../lib/tauri";
import { boardsStore } from "../../stores/boards";
import { runtimeStore } from "../../stores/tabRuntime";

export interface ChatQuestions {
  /** Nella conversazione c'è una scheda (permesso o domanda) a cui rispondere. */
  answerHere: boolean;
  /** La conversazione è ferma su una domanda a cui si risponde solo nel terminale. */
  inTerminal: boolean;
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
  { order, byId }: Pick<ChatViewState, "order" | "byId">,
  features: ChatFeatures | null,
): ChatQuestions {
  const tasks = useStore(boardsStore, (s) => (workspaceId ? s.boards[workspaceId]?.tasks : undefined));
  const inTerminal = useMemo(() => hasTerminalQuestion(order, byId), [order, byId]);

  // Un dialogo può finire senza un tasto (tempo scaduto, risposta data altrove) e l'agente non lo
  // dice: se il suo stato è ancora fermo su quella domanda, ha ripreso a lavorare.
  const wasInTerminal = useRef(inTerminal);
  useEffect(() => {
    const ended = wasInTerminal.current && !inTerminal;
    wasInTerminal.current = inTerminal;
    if (ended && runtimeStore.get(tabId)?.agent?.waitKind === "question") runtimeStore.userInput(tabId, true);
  }, [tabId, inTerminal]);

  return useMemo(() => {
    const all = Object.values(byId);
    const open = answerableQuestion(all, features);
    const asking = workerQuestion(tasks ?? [], tabId);
    return {
      inTerminal,
      answerHere: open !== null || hasAnswerablePermission(all, features),
      awaitingReply: open !== null || asking !== null,
      announcement: open ? questionAnnouncement(open.request) : asking && workerAnnouncement(asking.question),
      asking,
    };
  }, [byId, features, tasks, tabId, inTerminal]);
}
