import { useEffect, useRef } from "react";
import type { KeyboardEvent } from "react";
import { ArrowUp, Square } from "lucide-react";
import { interruptAssistant } from "../../app/actions/assistant";
import { sendDraft } from "../../app/actions/voice";
import { QUESTION_MAX, isAnswering } from "../../lib/assistant";
import { useStore } from "../../hooks/useStore";
import type { AssistantPhase } from "../../bindings/AssistantPhase";
import { assistantStore } from "../../stores/assistant";
import { voiceStore } from "../../stores/voice";
import { Button } from "../ui/button";

/** Altezza massima del campo (px): oltre, scorre. */
const FIELD_MAX = 160;

/** Il campo della domanda: Invio la manda, Maiusc+Invio va a capo. Mentre risponde c'è "Interrompi". */
export default function AssistantComposer({ phase }: { phase: AssistantPhase }) {
  const draft = useStore(assistantStore, (s) => s.draft);
  const input = useRef<HTMLTextAreaElement>(null);
  const answering = isAnswering(phase);
  const canSend = !answering && draft.trim() !== "";

  const correcting = useStore(voiceStore, (s) => s.phase === "correcting");

  // All'apertura, e quando una frase capita male torna qui da correggere.
  useEffect(() => input.current?.focus(), [correcting]);
  useEffect(() => {
    const el = input.current;
    if (!el) return;
    el.style.height = "auto";
    el.style.height = `${Math.min(el.scrollHeight, FIELD_MAX)}px`;
  }, [draft]);

  const send = () => {
    if (canSend) void sendDraft(draft);
  };

  const interrupt = () => {
    interruptAssistant();
    input.current?.focus();
  };

  const onKeyDown = (e: KeyboardEvent<HTMLTextAreaElement>) => {
    if (e.key !== "Enter" || e.shiftKey || e.nativeEvent.isComposing) return;
    e.preventDefault();
    send();
  };

  return (
    <div className="flex-none px-3 pb-3">
      <div className="flex flex-col gap-1.5 rounded-[20px] border border-border-strong bg-surface pb-2 pl-3 pr-2.5 pt-2.5 focus-within:border-[#3a4654]">
        <textarea
          ref={input}
          rows={1}
          aria-label="Messaggio per l'assistente"
          placeholder="Chiedi o di' cosa fare…"
          maxLength={QUESTION_MAX}
          value={draft}
          onChange={(e) => assistantStore.setDraft(e.target.value)}
          onKeyDown={onKeyDown}
          className="min-h-[26px] w-full resize-none border-0 bg-transparent px-1 pt-1 text-[13.5px] leading-[1.55] text-foreground outline-none placeholder:text-faint"
        />
        <div className="flex justify-end">
          {answering ? (
            <Button
              size="sm"
              variant="outline"
              className="rounded-full"
              disabled={phase === "stopping"}
              onClick={interrupt}
            >
              <Square aria-hidden="true" />
              Interrompi
            </Button>
          ) : (
            <Button
              size="icon"
              className="h-[30px] w-[30px] rounded-full"
              aria-label="Invia"
              title="Invia"
              disabled={!canSend}
              onClick={send}
            >
              <ArrowUp aria-hidden="true" />
            </Button>
          )}
        </div>
      </div>
    </div>
  );
}
