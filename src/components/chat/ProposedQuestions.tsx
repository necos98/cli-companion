import { useId, useState } from "react";
import { ChevronDown, ChevronUp, SquareTerminal } from "lucide-react";
import { openWorker } from "../../app/actions/view";
import { useStore } from "../../hooks/useStore";
import { askingKey, hasNewQuestion, proposedHeading } from "../../lib/chatQuestions";
import type { AskingTask } from "../../lib/chatQuestions";
import { tabsStore } from "../../stores/tabs";
import WorkerQuestionForm from "../questions/WorkerQuestionForm";
import { useReturnFocus } from "../questions/useReturnFocus";
import { Button } from "../ui/button";

interface Props {
  /** La chat che ha proposto i task: qui torna la tastiera dopo una risposta. */
  tabId: string;
  workspaceId: string;
  questions: readonly AskingTask[];
}

/** La domanda di un worker, con il titolo del suo task e come raggiungerlo. */
function ProposedQuestion({ tabId, workspaceId, task, question }: Omit<Props, "questions"> & AskingTask) {
  const titleId = useId();
  const returnFocus = useReturnFocus(tabId);
  const sessionOpen = useStore(tabsStore, (tabs) => tabs.some((tab) => tab.key === task.session));
  return (
    <li aria-labelledby={titleId} className="flex flex-col gap-2.5 border-t px-3.5 py-3">
      <div className="flex items-start gap-2">
        <h4 id={titleId} className="m-0 min-w-0 flex-1 break-words text-[13px] font-medium leading-6">
          {task.title}
        </h4>
        <Button
          type="button"
          variant="ghost"
          size="sm"
          className="h-6 flex-none px-2"
          onClick={() => openWorker(workspaceId, task)}
        >
          <SquareTerminal aria-hidden="true" />
          {sessionOpen ? "Apri la sessione" : "Apri il task"}
        </Button>
      </div>
      <WorkerQuestionForm workspaceId={workspaceId} task={task} question={question} onAnswered={returnFocus} />
    </li>
  );
}

/**
 * Le domande dei worker nati dalle proposte di questa chat, sopra il suo composer, che resta libero.
 * Si riducono a una riga; una domanda nuova le riapre.
 */
export default function ProposedQuestions({ tabId, workspaceId, questions }: Props) {
  const listId = useId();
  const [open, setOpen] = useState(true);
  const [shown, setShown] = useState(questions);
  if (shown !== questions) {
    setShown(questions);
    if (hasNewQuestion(shown, questions)) setOpen(true);
  }
  const heading = proposedHeading(questions.length);
  const Chevron = open ? ChevronDown : ChevronUp;
  return (
    <section
      aria-label={heading}
      className="mb-2 flex max-h-[40cqh] flex-col overflow-hidden rounded-xl border border-status-attention/45 bg-surface text-[13px]"
    >
      <h3 className="m-0 flex-none">
        <button
          type="button"
          aria-expanded={open}
          aria-controls={listId}
          onClick={() => setOpen(!open)}
          className="flex w-full items-center gap-2 rounded-xl px-3.5 py-2 text-left text-xs font-medium text-status-attention hover:bg-surface-2 focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-inset focus-visible:ring-ring"
        >
          <span className="min-w-0 flex-1 truncate">{heading}</span>
          <Chevron className="h-3.5 w-3.5 flex-none" aria-hidden="true" />
        </button>
      </h3>
      {/* Ridotta resta montata: un invio in corso, o il suo errore, non va perso. */}
      <ul id={listId} hidden={!open} className="m-0 min-h-0 list-none overflow-y-auto p-0">
        {questions.map((asking) => (
          <ProposedQuestion key={askingKey(asking)} tabId={tabId} workspaceId={workspaceId} {...asking} />
        ))}
      </ul>
    </section>
  );
}
