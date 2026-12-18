import { useMemo } from "react";
import { answerWorkerQuestion } from "../../app/actions/chatQuestions";
import { answerText, workerQuestionRequest } from "../../lib/chatQuestions";
import type { Task } from "../../lib/board";
import type { QuestionReply } from "../../lib/tauri";
import { draftKey } from "../../stores/questionDrafts";
import QuestionForm from "./QuestionForm";

interface Props {
  workspaceId: string;
  task: Task;
  question: NonNullable<Task["question"]>;
  /** Si sta rispondendo; false se la risposta non è stata accettata. */
  onAnswered?: (answered: boolean) => void;
}

/**
 * La domanda di un worker con le risposte suggerite e il testo libero. È la stessa in ogni
 * punto dell'app: la bozza è una sola, e la risposta data in uno la chiude ovunque.
 */
export default function WorkerQuestionForm({ workspaceId, task, question, onAnswered }: Props) {
  const request = useMemo(() => workerQuestionRequest(question), [question]);
  const reply = async (answer: QuestionReply) => {
    if (answer.kind !== "answer") return null;
    onAnswered?.(true);
    const text = answerText(request.fields[0], answer.answers[0]);
    const error = await answerWorkerQuestion(workspaceId, task.id, question.id, text);
    if (error !== null) onAnswered?.(false);
    return error;
  };
  return (
    <QuestionForm
      request={request}
      draft={draftKey(workspaceId, `${task.id}:${question.id}`)}
      submitLabel="Invia risposta"
      onReply={reply}
    />
  );
}
