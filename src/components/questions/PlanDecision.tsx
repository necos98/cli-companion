import type { ReactNode } from "react";
import { useStore } from "../../hooks/useStore";
import { questionDraftsStore } from "../../stores/questionDrafts";
import { Button } from "../ui/button";
import AnswerTextarea from "./AnswerTextarea";
import ReplyError from "./ReplyError";
import { useReply } from "./useReply";
import type { SendReply } from "./useReply";

/** Voce della bozza con la nota per l'agente: un piano non ha campi. */
const NOTE = "note";

interface Props {
  /** Dove sta la bozza (`draftKey`). */
  draft: string;
  onReply: SendReply;
  children?: ReactNode;
}

/** Approvare il piano o rimandarlo indietro, con una nota facoltativa. */
export default function PlanDecision({ draft: key, onReply, children }: Props) {
  const note = useStore(questionDraftsStore, (s) => s[key]?.[NOTE]?.text ?? "");
  const { busy, error, send } = useReply(key, onReply);
  const written = note.trim() !== "";
  return (
    <div className="flex flex-col gap-2.5">
      <fieldset disabled={busy} className="m-0 min-w-0 border-0 p-0">
        <AnswerTextarea
          label="Nota per l'agente, se il piano va rivisto (facoltativa)"
          placeholder="Cosa cambiare, se il piano va rivisto (facoltativo)"
          value={note}
          onChange={(text) => questionDraftsStore.write(key, { [NOTE]: { selected: [], other: false, text } })}
        />
      </fieldset>
      {written && (
        <p className="m-0 text-xs text-faint">La nota parte con «Continua a pianificare»: cancellala per approvare.</p>
      )}
      <ReplyError text={error} />
      <div className="flex flex-wrap items-center gap-1.5">
        {/* L'approvazione non porta testo: una nota scritta andrebbe persa. */}
        <Button size="sm" disabled={busy || written} onClick={() => void send({ kind: "answer", answers: [] })}>
          Approva
        </Button>
        <Button
          size="sm"
          variant="outline"
          disabled={busy}
          onClick={() => void send({ kind: "decline", note: written ? note : null })}
        >
          Continua a pianificare
        </Button>
        {children}
      </div>
    </div>
  );
}
