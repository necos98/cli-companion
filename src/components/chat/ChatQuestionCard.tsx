import { useEffect, useId } from "react";
import { questionToTerminal, replyChatQuestion } from "../../app/actions/chatQuestions";
import { canAnswerQuestion, questionHeading, questionOutcome } from "../../lib/chatQuestions";
import type { QuestionItem } from "../../lib/chatQuestions";
import type { ChatFeatures, QuestionReply } from "../../lib/tauri";
import { cn } from "../../lib/utils";
import { draftKey, questionDraftsStore } from "../../stores/questionDrafts";
import PlanDecision from "../questions/PlanDecision";
import QuestionForm from "../questions/QuestionForm";
import QuestionRecord from "../questions/QuestionRecord";
import { useReturnFocus } from "../questions/useReturnFocus";
import Markdown from "../tasks/Markdown";
import { Button } from "../ui/button";

interface Props {
  tabId: string;
  item: QuestionItem;
  features: ChatFeatures | null;
  /** Porta al terminale. */
  onOpenTerminal?: () => void;
}

/** I due modi di non dare a un server i dati che chiede. */
function FormRefusals({ busy, send }: { busy: boolean; send: (reply: QuestionReply) => void }) {
  return (
    <>
      <Button
        size="sm"
        type="button"
        variant="outline"
        disabled={busy}
        title="Risponde che non vuoi dare questi dati"
        onClick={() => send({ kind: "decline", note: null })}
      >
        Rifiuta
      </Button>
      <Button
        size="sm"
        type="button"
        variant="ghost"
        disabled={busy}
        title="Chiude la richiesta senza una risposta"
        onClick={() => send({ kind: "cancel" })}
      >
        Annulla
      </Button>
    </>
  );
}

/** I comandi di una domanda aperta. Spariscono con la risposta: la tastiera torna al composer. */
function Answering({ tabId, item, onOpenTerminal }: Omit<Props, "features">) {
  const returnFocus = useReturnFocus(tabId);
  const { request } = item;
  const isForm = request.ask === "form";
  const reply = async (answer: QuestionReply) => {
    returnFocus(true);
    const error = await replyChatQuestion(tabId, item.id, answer);
    if (error !== null) returnFocus(false);
    return error;
  };
  const toTerminal = onOpenTerminal && (
    <Button
      size="sm"
      type="button"
      variant="ghost"
      className="ml-auto"
      onClick={() => void questionToTerminal(tabId, item.id).then((released) => released && onOpenTerminal())}
    >
      Rispondi nel terminale
    </Button>
  );
  const shared = { draft: draftKey(tabId, item.id), onReply: reply };
  if (request.ask === "plan") return <PlanDecision {...shared}>{toTerminal}</PlanDecision>;
  return (
    <QuestionForm {...shared} request={request} submitLabel={isForm ? "Invia" : "Invia risposta"}>
      {(send, busy) => (
        <>
          {isForm && <FormRefusals busy={busy} send={send} />}
          {toTerminal}
        </>
      )}
    </QuestionForm>
  );
}

/**
 * Una domanda dell'agente, un piano da approvare o un modulo: si risponde dalla scheda se la
 * domanda è aperta e l'agente lo permette, e la scheda resta con ciò che si è scelto. Non si
 * annuncia da sola (può essere lunga): lo fa `ChatNotices`, in breve.
 */
export default function ChatQuestionCard({ tabId, item, features, onOpenTerminal }: Props) {
  const headingId = useId();
  const { request, state } = item;
  const answerable = canAnswerQuestion(item, features);
  const outcome = questionOutcome(item);

  // Una bozza non serve più quando la domanda si chiude, anche altrove: può contenere un segreto.
  const closed = state.kind !== "open";
  const settled = closed && state.kind !== "in-terminal";
  useEffect(() => {
    if (closed) questionDraftsStore.forget(draftKey(tabId, item.id));
  }, [closed, tabId, item.id]);

  return (
    <section
      aria-labelledby={headingId}
      aria-live="off"
      className={cn(
        "flex flex-col gap-2.5 rounded-xl border bg-base px-3.5 py-[13px] text-[13px]",
        settled ? "border-border" : "border-status-attention/45",
      )}
    >
      <h3
        id={headingId}
        className={cn(
          "m-0 text-[11px] font-medium uppercase tracking-[0.07em]",
          settled ? "text-text-secondary" : "text-status-attention",
        )}
      >
        {questionHeading(request, settled)}
      </h3>
      {request.body !== null &&
        (request.ask === "plan" ? (
          <div
            role="region"
            aria-label="Testo del piano"
            tabIndex={0}
            className="max-h-[420px] overflow-y-auto rounded-lg bg-background px-3 py-2.5 leading-[1.65] focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring"
          >
            <Markdown source={request.body} />
          </div>
        ) : (
          <p className="m-0 whitespace-pre-wrap break-words">{request.body}</p>
        ))}
      {answerable ? (
        <Answering tabId={tabId} item={item} onOpenTerminal={onOpenTerminal} />
      ) : (
        <>
          <QuestionRecord request={request} reply={state.kind === "answered" ? state.reply : null} />
          {outcome && <p className="m-0 text-xs text-muted-foreground">{outcome}</p>}
          {(state.kind === "in-terminal" || state.kind === "open") && onOpenTerminal && (
            <Button size="sm" variant="outline" className="self-start" onClick={onOpenTerminal}>
              Rispondi nel terminale
            </Button>
          )}
        </>
      )}
    </section>
  );
}
