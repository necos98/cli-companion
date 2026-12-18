import { useId } from "react";
import type { AskingTask } from "../../lib/chatQuestions";
import WorkerQuestionForm from "../questions/WorkerQuestionForm";
import { useReturnFocus } from "../questions/useReturnFocus";

interface Props extends AskingTask {
  tabId: string;
  workspaceId: string;
}

/** La domanda in sospeso del worker del tab, sopra il composer della sua chat. */
export default function WorkerQuestionCard({ tabId, workspaceId, task, question }: Props) {
  const headingId = useId();
  const returnFocus = useReturnFocus(tabId);
  return (
    <section
      aria-labelledby={headingId}
      className="mb-2 flex max-h-[50vh] flex-col gap-2.5 overflow-y-auto rounded-xl border border-status-attention/45 bg-surface px-3.5 py-3 text-[13px]"
    >
      <h3 id={headingId} className="m-0 text-[11px] font-medium uppercase tracking-[0.07em] text-status-attention">
        Domanda del worker
      </h3>
      <WorkerQuestionForm workspaceId={workspaceId} task={task} question={question} onAnswered={returnFocus} />
    </section>
  );
}
