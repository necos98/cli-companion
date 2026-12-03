import { useEffect, useRef, useState } from "react";
import { Send, Square } from "lucide-react";
import { interruptChat, sendChatMessage } from "../../app/actions/chat";
import type { ChatFeatures } from "../../lib/tauri";
import { Button } from "../ui/button";

interface Props {
  tabId: string;
  features: ChatFeatures | null;
  /** Sessione non pronta o terminata: non si puo' scrivere. */
  disabled: boolean;
  /** L'agente aspetta una risposta nel terminale: si puo' solo interrompere. */
  awaitingAnswer: boolean;
  /** Il pannello riceve la tastiera: il campo prende il focus. */
  focused: boolean;
}

/** Campo di scrittura: Invio invia, Maiusc+Invio va a capo. */
export default function ChatComposer({ tabId, features, disabled, awaitingAnswer, focused }: Props) {
  const [text, setText] = useState("");
  const [sending, setSending] = useState(false);
  const inputRef = useRef<HTMLTextAreaElement>(null);
  const readOnly = disabled || awaitingAnswer;
  const canSend = !readOnly && !sending && text.trim() !== "";

  useEffect(() => {
    if (focused && !readOnly) inputRef.current?.focus();
  }, [focused, readOnly]);

  const send = async () => {
    if (!canSend) return;
    setSending(true);
    const sent = await sendChatMessage(tabId, text.trim());
    setSending(false);
    if (sent) setText("");
  };

  return (
    <div className="flex items-end gap-2 border-t bg-surface px-3 py-2">
      <textarea
        ref={inputRef}
        aria-label="Messaggio all'agente"
        placeholder="Scrivi all'agente…"
        rows={2}
        value={text}
        disabled={readOnly}
        // Durante l'invio il campo resta attivo (e col focus) ma non modificabile.
        readOnly={sending}
        onChange={(e) => setText(e.target.value)}
        onKeyDown={(e) => {
          if (e.key !== "Enter" || e.shiftKey || e.nativeEvent.isComposing) return;
          e.preventDefault();
          void send();
        }}
        className="min-h-0 flex-1 resize-none rounded-md border border-input bg-base px-2.5 py-1.5 text-sm placeholder:text-faint focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring disabled:opacity-50"
      />
      {features?.interrupt === true && (
        <Button variant="outline" size="sm" onClick={() => interruptChat(tabId)} disabled={disabled}>
          <Square /> Interrompi
        </Button>
      )}
      <Button size="sm" onClick={() => void send()} disabled={!canSend} aria-label="Invia messaggio">
        <Send /> Invia
      </Button>
    </div>
  );
}
