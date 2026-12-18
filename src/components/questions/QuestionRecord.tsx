import { answerText } from "../../lib/chatQuestions";
import type { QuestionReply, QuestionRequest } from "../../lib/tauri";

interface Props {
  request: QuestionRequest;
  /** La risposta data; null se non c'è (o non si conosce). */
  reply: QuestionReply | null;
}

/** Una domanda a cui non si risponde (più) da qui: cosa chiedeva e, se c'è, cosa si è risposto. */
export default function QuestionRecord({ request, reply }: Props) {
  if (reply?.kind === "decline" && reply.note) {
    return <p className="m-0 whitespace-pre-wrap break-words text-text-secondary">{reply.note}</p>;
  }
  if (request.fields.length === 0) return null;
  const answers = reply?.kind === "answer" ? reply.answers : null;
  return (
    <dl className="m-0 flex flex-col gap-2.5">
      {request.fields.map((field) => (
        <div key={field.key}>
          <dt className="whitespace-pre-wrap break-words">{field.prompt}</dt>
          {answers ? (
            <dd className="m-0 mt-1 whitespace-pre-wrap break-words border-l-2 border-border-strong pl-2.5 text-text-secondary">
              {answerText(
                field,
                answers.find((answer) => answer.key === field.key),
              )}
            </dd>
          ) : (
            !reply &&
            field.input.kind === "choice" &&
            field.input.options.map((option) => (
              <dd key={option.value} className="m-0 mt-1 break-words pl-2.5 text-xs text-text-secondary">
                {option.label}
              </dd>
            ))
          )}
        </div>
      ))}
    </dl>
  );
}
