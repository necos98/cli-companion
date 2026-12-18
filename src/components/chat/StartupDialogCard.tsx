import { useEffect, useId, useRef, useState } from "react";
import { FolderLock } from "lucide-react";
import { answerStartup, showTerminalPeek } from "../../app/actions/terminalPeek";
import type { StartupDialog } from "../../bindings/StartupDialog";
import { paneHandles } from "../../lib/terminalScreen";
import { Button } from "../ui/button";

interface Props {
  tabId: string;
  dialog: StartupDialog;
}

/**
 * Il dialogo con cui l'agente si ferma prima di cominciare, con le sue risposte. Nessuna e'
 * preselezionata o data da sola: decide sempre un clic dell'utente.
 */
export default function StartupDialogCard({ tabId, dialog }: Props) {
  const titleId = useId();
  const [answering, setAnswering] = useState(false);

  // Con la risposta la scheda sparisce, e la tastiera con lei: torna alla chat, se non e' gia' altrove.
  const answered = useRef(false);
  useEffect(
    () => () => {
      if (answered.current && document.activeElement === document.body) paneHandles.of(tabId).focusComposer?.();
    },
    [tabId],
  );

  const answer = async (choice: string) => {
    answered.current = true;
    setAnswering(true);
    await answerStartup(tabId, choice);
    setAnswering(false);
  };

  // Prima cio' che fa proseguire, poi cio' che chiude.
  const choices = [...dialog.choices].sort((a, b) => Number(a.ends_session) - Number(b.ends_session));
  return (
    <section
      aria-labelledby={titleId}
      className="rounded-xl border border-status-attention/40 bg-surface px-3.5 py-3 text-[13px]"
    >
      <h3 id={titleId} className="m-0 flex items-center gap-2 text-[13.5px] font-medium">
        <FolderLock className="h-4 w-4 flex-none text-status-attention" aria-hidden="true" />
        {dialog.title}
      </h3>
      <p className="mb-0 mt-2 break-all font-mono text-xs text-foreground">{dialog.subject}</p>
      <p className="mb-0 mt-2 text-xs leading-relaxed text-text-secondary">{dialog.explanation}</p>
      <div className="mt-3 flex flex-wrap items-center gap-2">
        {choices.map((choice) => (
          <Button
            key={choice.id}
            size="sm"
            variant={choice.ends_session ? "outline" : "default"}
            disabled={answering}
            onClick={() => void answer(choice.id)}
          >
            {choice.label}
          </Button>
        ))}
        <Button size="sm" variant="ghost" className="ml-auto" onClick={() => showTerminalPeek(tabId)}>
          Mostra il terminale
        </Button>
      </div>
    </section>
  );
}
