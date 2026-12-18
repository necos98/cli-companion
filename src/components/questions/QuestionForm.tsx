import type { ReactNode } from "react";
import { Loader2 } from "lucide-react";
import { useStore } from "../../hooks/useStore";
import { draftReply, fieldDraft, fieldName, missingField } from "../../lib/chatQuestions";
import type { QuestionDraft } from "../../lib/chatQuestions";
import type { QuestionReply, QuestionRequest } from "../../lib/tauri";
import { questionDraftsStore } from "../../stores/questionDrafts";
import { Button } from "../ui/button";
import QuestionFieldInput from "./QuestionFieldInput";
import ReplyError from "./ReplyError";
import { useReply } from "./useReply";
import type { SendReply } from "./useReply";

interface Props {
  request: QuestionRequest;
  /** Dove sta la bozza (`draftKey`). */
  draft: string;
  submitLabel: string;
  onReply: SendReply;
  /** Altre scelte, dopo Invia. */
  children?: (send: (reply: QuestionReply) => void, busy: boolean) => ReactNode;
}

const NO_ANSWERS: QuestionDraft = {};

/** Le domande, o i campi di un modulo, con la loro risposta. */
export default function QuestionForm({ request, draft: key, submitLabel, onReply, children }: Props) {
  const draft = useStore(questionDraftsStore, (s) => s[key]) ?? NO_ANSWERS;
  const { busy, error, setError, send } = useReply(key, onReply);

  const submit = () => {
    const missing = missingField(request, draft);
    if (missing) setError(`Manca la risposta a «${fieldName(missing)}»`);
    else void send(draftReply(request, draft));
  };

  return (
    <form
      noValidate
      className="flex flex-col gap-3.5"
      onSubmit={(e) => {
        e.preventDefault();
        submit();
      }}
    >
      <fieldset disabled={busy} className="m-0 flex min-w-0 flex-col gap-4 border-0 p-0">
        {request.fields.map((field) => (
          <QuestionFieldInput
            key={field.key}
            field={field}
            draft={fieldDraft(draft, field)}
            onChange={(next) => {
              setError(null);
              questionDraftsStore.write(key, { ...draft, [field.key]: next });
            }}
          />
        ))}
      </fieldset>
      <ReplyError text={error} />
      <div className="flex flex-wrap items-center gap-1.5">
        <Button type="submit" size="sm" disabled={busy}>
          {busy && <Loader2 className="animate-spin motion-reduce:animate-none" aria-hidden="true" />}
          {submitLabel}
        </Button>
        {children?.((reply) => void send(reply), busy)}
      </div>
    </form>
  );
}
