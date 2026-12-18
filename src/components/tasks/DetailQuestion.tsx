import { SquareTerminal } from "lucide-react";
import { formatRelative, statusLabel } from "../../lib/board";
import type { Task } from "../../lib/board";
import { isPlan } from "../../lib/plan";
import { Button } from "../ui/button";
import DetailSection from "./DetailSection";

/** Dove si risponde: qui la domanda si legge soltanto, e si chiude quando il worker riceve la risposta. */
const ANSWER_HINT = "Rispondi da «In attesa di te» o nella sessione del worker: la domanda si chiude da sola.";

interface Props {
  task: Task;
  now: number;
  /** Il tab del worker è aperto: si può andare alla sua sessione. */
  canOpenSession: boolean;
  /** Torna ai terminali e mette a fuoco il tab del worker. */
  onOpenSession: () => void;
}

/**
 * Domanda in sospeso del worker (o del pianificatore): testo, risposte suggerite e
 * da quanto tempo aspetta. Si risponde nella sessione del worker, che il pulsante
 * apre quando il suo tab c'è ancora.
 */
export default function DetailQuestion({ task, now, canOpenSession, onOpenSession }: Props) {
  const question = task.question;
  if (!question) return null;
  return (
    <DetailSection title={isPlan(task) ? "Domanda del pianificatore" : "Domanda del worker"}>
      <div className="flex flex-col gap-1.5 rounded-md border border-primary/40 bg-surface px-3 py-2 text-[13px]">
        <p className="text-[11px] font-medium text-primary">{statusLabel("question")}</p>
        <p className="whitespace-pre-line break-words">{question.text}</p>
        {question.options && question.options.length > 0 && (
          <ul className="list-disc pl-4 text-xs text-text-secondary">
            {question.options.map((option) => (
              <li key={option} className="break-words">
                {option}
              </li>
            ))}
          </ul>
        )}
        <p className="text-[11px] text-muted-foreground">Chiesta {formatRelative(question.asked_at, now)}</p>
        <p className="text-[11px] text-text-secondary">{ANSWER_HINT}</p>
        {canOpenSession && (
          <Button
            type="button"
            size="sm"
            variant="outline"
            onClick={onOpenSession}
            className="mt-1 h-7 self-start px-2.5 text-xs"
          >
            <SquareTerminal className="!size-3.5" aria-hidden="true" /> Apri la sessione
          </Button>
        )}
      </div>
    </DetailSection>
  );
}
