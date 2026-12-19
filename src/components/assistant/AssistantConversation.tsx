import { memo, useEffect, useRef } from "react";
import type { MouseEvent } from "react";
import { Check, LoaderCircle, X } from "lucide-react";
import { askAssistant, retryAssistant } from "../../app/actions/assistant";
import { openAgentSettings } from "../../app/actions/settings";
import { EXAMPLES, phaseText } from "../../lib/assistant";
import type { AssistantItem } from "../../bindings/AssistantItem";
import type { AssistantView } from "../../bindings/AssistantView";
import { cn } from "../../lib/utils";
import { Button } from "../ui/button";
import AssistantRequestCard from "./AssistantRequestCard";

/** Entro questi pixel dal fondo la conversazione segue ciò che arriva. */
const FOLLOW_PX = 60;

type ActionItem = Extract<AssistantItem, { kind: "action" }>;

function ActionRow({ item }: { item: ActionItem }) {
  const Icon = item.state === "running" ? LoaderCircle : item.state === "done" ? Check : X;
  return (
    <div className="flex items-start gap-2 text-[12px] text-faint">
      <Icon
        aria-hidden="true"
        className={cn(
          "mt-[3px] h-3 w-3 flex-none",
          item.state === "running" && "motion-safe:animate-spin",
          item.state === "failed" && "text-destructive",
        )}
      />
      <span className="min-w-0 break-words">
        {item.label}
        {item.detail && <span className="text-text-secondary"> · {item.detail}</span>}
        {item.state === "failed" && !item.detail && " · non riuscito"}
      </span>
    </div>
  );
}

const Item = memo(function Item({ item, last }: { item: AssistantItem; last: boolean }) {
  switch (item.kind) {
    case "user":
      return (
        <p className="max-w-[85%] self-end whitespace-pre-wrap break-words rounded-2xl bg-surface-2 px-3 py-2 text-[13px]">
          {item.text}
        </p>
      );
    // Solo testo: ciò che scrive il modello non diventa mai HTML o un link.
    case "answer":
      return <p className="whitespace-pre-wrap break-words text-[13.5px] leading-[1.6]">{item.text}</p>;
    case "action":
      return <ActionRow item={item} />;
    case "request":
      return <AssistantRequestCard item={item} />;
    case "interrupted":
      return <p className="text-[12px] text-faint">Risposta interrotta.</p>;
    case "problem":
      return (
        <div className="flex flex-col items-start gap-2 rounded-xl border border-destructive/45 px-3 py-2.5 text-[12.5px]">
          <p className="break-words">{item.text}</p>
          {last && (
            <div className="flex gap-1.5">
              <Button size="sm" variant="outline" onClick={retryAssistant}>
                Riprova
              </Button>
              {item.problem === "unsupported" && (
                <Button size="sm" variant="ghost" onClick={openAgentSettings}>
                  Apri Agenti
                </Button>
              )}
            </div>
          )}
        </div>
      );
  }
});

function Examples() {
  return (
    <div className="flex flex-col items-start gap-2">
      <p className="text-[13px] text-text-secondary">Chiedimi cosa succede, o dimmi cosa fare. Per esempio:</p>
      {EXAMPLES.map((text) => (
        <button
          key={text}
          type="button"
          onClick={() => void askAssistant(text)}
          className="rounded-2xl border px-3 py-1.5 text-left text-[12.5px] text-text-secondary hover:bg-surface-2 hover:text-foreground focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring"
        >
          {text}
        </button>
      ))}
    </div>
  );
}

/** Domande, risposte, azioni e richieste, dall'alto in basso. Segue il fondo finché l'utente non scorre indietro. */
export default function AssistantConversation({ view }: { view: AssistantView }) {
  const scroller = useRef<HTMLDivElement>(null);
  const following = useRef(true);
  const status = phaseText(view);

  useEffect(() => {
    const el = scroller.current;
    if (el && following.current) el.scrollTop = el.scrollHeight;
  }, [view.items, status]);

  const onScroll = () => {
    const el = scroller.current;
    if (el) following.current = el.scrollHeight - el.scrollTop - el.clientHeight < FOLLOW_PX;
  };

  // I bottoni della conversazione spariscono una volta usati: la tastiera resta nel pannello.
  const onClick = (e: MouseEvent) => {
    if (e.target instanceof Element && e.target.closest("button")) scroller.current?.focus();
  };

  return (
    <div
      ref={scroller}
      onScroll={onScroll}
      onClick={onClick}
      role="region"
      aria-label="Conversazione"
      tabIndex={0}
      className="flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto px-4 py-4 focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-inset focus-visible:ring-ring"
    >
      {view.items.length === 0 && <Examples />}
      {view.items.map((item, i) => (
        <Item key={item.id} item={item} last={i === view.items.length - 1} />
      ))}
      {status !== null && (
        <p className="flex items-center gap-2 text-[12px] text-faint">
          <span
            aria-hidden="true"
            className="h-[7px] w-[7px] flex-none rounded-full bg-status-running motion-safe:animate-pulse"
          />
          {status}
        </p>
      )}
    </div>
  );
}
