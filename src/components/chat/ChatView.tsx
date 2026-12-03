import { useCallback, useSyncExternalStore } from "react";
import { choosePaneView } from "../../app/actions/chat";
import { chatKeeper } from "../../app/chatKeeper";
import { hasAnswerablePermission } from "../../lib/chatFormat";
import ChatComposer from "./ChatComposer";
import ChatMessageList from "./ChatMessageList";
import { Button } from "../ui/button";

interface Props {
  tabId: string;
  agentId: string;
  /** Il pannello riceve la tastiera. */
  focused: boolean;
  /** Il pannello e' visibile. */
  active: boolean;
  /** L'agente aspetta una risposta (permesso o domanda): il composer e' in sola lettura. */
  awaitingAnswer: boolean;
}

/**
 * Chat di un tab: legge la sessione dal `chatKeeper` (che sopravvive ai cambi
 * di vista) e mostra caricamento, errore con "Riprova", elenco e composer.
 */
export default function ChatView({ tabId, agentId, focused, active, awaitingAnswer }: Props) {
  const subscribe = useCallback(
    (listener: () => void) => chatKeeper.subscribe(tabId, agentId, listener),
    [tabId, agentId],
  );
  const getSnapshot = useCallback(() => chatKeeper.get(tabId), [tabId]);
  const session = useSyncExternalStore(subscribe, getSnapshot);
  const { status, error, features, chat } = session;

  if (status === "error") {
    return (
      <div role="alert" className="flex h-full flex-col items-center justify-center gap-3 px-6 text-center text-sm">
        <p className="text-destructive">{error}</p>
        <Button variant="outline" size="sm" onClick={() => chatKeeper.retry(tabId)}>
          Riprova
        </Button>
      </div>
    );
  }

  const empty = chat.order.length === 0;
  // Un permesso a cui si risponde dalla card non va cercato nel terminale.
  const answerHere = awaitingAnswer && hasAnswerablePermission(Object.values(chat.byId), features);
  return (
    <div className="flex h-full min-h-0 flex-col">
      {empty ? (
        <div className="flex flex-1 items-center justify-center px-6 text-center text-sm text-muted-foreground">
          {status === "loading" ? "Apertura della chat…" : "Nessun messaggio: scrivi all'agente"}
        </div>
      ) : (
        <ChatMessageList tabId={tabId} order={chat.order} byId={chat.byId} features={features} />
      )}
      {chat.closed && (
        <p className="border-t px-4 py-2 text-xs text-status-attention">
          La sessione e' terminata{chat.closedReason ? `: ${chat.closedReason}` : "."}
        </p>
      )}
      {awaitingAnswer && !answerHere && (
        <div role="status" className="flex items-center gap-3 border-t px-4 py-2 text-xs text-status-attention">
          <p className="flex-1">L'agente aspetta una risposta nel terminale (permesso o domanda).</p>
          <Button variant="outline" size="sm" onClick={() => choosePaneView(tabId, "terminal")}>
            Apri il terminale
          </Button>
        </div>
      )}
      <ChatComposer
        tabId={tabId}
        features={features}
        disabled={status !== "ready" || chat.closed}
        awaitingAnswer={awaitingAnswer}
        focused={focused && active}
      />
    </div>
  );
}
