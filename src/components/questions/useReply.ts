import { useRef, useState } from "react";
import type { QuestionReply } from "../../lib/tauri";
import { questionDraftsStore } from "../../stores/questionDrafts";

/** Invia la risposta: ritorna l'errore da mostrare, null se è stata accettata. */
export type SendReply = (reply: QuestionReply) => Promise<string | null>;

/**
 * Una risposta parte una volta sola: durante l'invio un secondo clic non fa nulla, un errore
 * riapre i comandi. La bozza `draft` si dimentica quando la risposta è accettata.
 */
export function useReply(draft: string, onReply: SendReply) {
  const sending = useRef(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const send = async (reply: QuestionReply) => {
    if (sending.current) return;
    sending.current = true;
    setBusy(true);
    setError(null);
    const failure = await onReply(reply);
    sending.current = false;
    setError(failure);
    setBusy(false);
    if (failure === null) questionDraftsStore.forget(draft);
  };
  return { busy, error, setError, send };
}
