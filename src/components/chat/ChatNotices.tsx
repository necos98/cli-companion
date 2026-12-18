import { showTerminalPeek } from "../../app/actions/terminalPeek";
import type { StartupNotice } from "../../lib/chatStartup";
import { paneHandles } from "../../lib/terminalScreen";
import { chatSendsStore } from "../../stores/chatSends";
import { useStore } from "../../hooks/useStore";
import { Button } from "../ui/button";
import StartupDialogCard from "./StartupDialogCard";

interface Props {
  tabId: string;
  agentName: string;
  /** L'avvio e' fermo, o e' finito prima di cominciare. */
  startup: StartupNotice | undefined;
  closed: boolean;
  closedReason: string | null;
  /** L'agente aspetta una risposta da dare nel terminale. */
  awaitingTerminal: boolean;
  /** Nel terminale e' gia' stato scritto qualcosa: forse la risposta c'e' e l'operazione e' in corso. */
  maybeAnswered: boolean;
  /** Il riquadro del terminale e' gia' aperto. */
  peekOpen: boolean;
  /** Una domanda a cui rispondere nella chat, in breve: la sua scheda non si annuncia da sola. */
  announcement: string | null;
}

/**
 * Cio' che ferma la conversazione, sopra il composer: il dialogo di avvio con le sue risposte, la
 * risposta da dare nel terminale, il messaggio trattenuto, la sessione finita. La regione resta
 * nella pagina anche vuota, cosi' i lettori di schermo annunciano cio' che vi compare.
 */
export default function ChatNotices(props: Props) {
  const { tabId, agentName, startup, closed, closedReason, awaitingTerminal, maybeAnswered } = props;
  const { peekOpen, announcement } = props;
  const held = useStore(chatSendsStore, (s) => s[tabId] === "held");
  const waiting = startup?.kind === "waiting";
  const dialog = waiting ? startup.dialog : null;
  const reason = startup?.kind === "ended" ? startup.reason : closedReason;
  const ended = startup?.kind === "ended" || closed;

  const cancelSend = () => {
    chatSendsStore.cancel(tabId);
    // Il pulsante sparisce: la tastiera torna al testo.
    paneHandles.of(tabId).focusComposer?.();
  };
  const showTerminal = !peekOpen && (
    <Button variant="outline" size="sm" onClick={() => showTerminalPeek(tabId)}>
      Mostra il terminale
    </Button>
  );
  return (
    <div role="status" className="flex flex-col gap-2 text-xs [&:not(:empty)]:pb-2">
      {announcement && <p className="sr-only">{announcement}</p>}
      {dialog && <StartupDialogCard tabId={tabId} dialog={dialog} />}
      {ended ? (
        <div className="flex items-center gap-3 text-status-attention">
          <p className="m-0 flex-1">La sessione è terminata{reason ? `: ${reason}` : "."}</p>
          {startup?.kind === "ended" && showTerminal}
        </div>
      ) : (
        ((waiting && !dialog) || awaitingTerminal) && (
          <div className="flex items-center gap-3 text-status-attention">
            <p className="m-0 flex-1">
              {maybeAnswered
                ? `${agentName} ha una richiesta aperta nel terminale. Se hai già risposto, potrai scrivere appena l'operazione finisce.`
                : `${agentName} aspetta una risposta nel terminale.`}
            </p>
            {showTerminal}
          </div>
        )
      )}
      {held && waiting && (
        <div className="flex items-center gap-3 text-text-secondary">
          <p className="m-0 flex-1">Il messaggio parte da solo appena {agentName} è pronto.</p>
          <Button variant="ghost" size="sm" onClick={cancelSend}>
            Annulla l'invio
          </Button>
        </div>
      )}
    </div>
  );
}
