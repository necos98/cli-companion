import { useEffect, useState } from "react";
import type { KeyboardEvent } from "react";
import { MessageSquarePlus, X } from "lucide-react";
import { closeAssistant, interruptAssistant, refreshAssistant, renewAssistant } from "../../app/actions/assistant";
import { interruptVoice } from "../../app/actions/voice";
import { announcement, isAnswering } from "../../lib/assistant";
import { useStore } from "../../hooks/useStore";
import type { AssistantView } from "../../bindings/AssistantView";
import { assistantStore } from "../../stores/assistant";
import { voiceStore } from "../../stores/voice";
import { Button } from "../ui/button";
import AssistantComposer from "./AssistantComposer";
import AssistantConsent from "./AssistantConsent";
import AssistantConversation from "./AssistantConversation";
import VoiceBar from "./VoiceBar";

const ICON_BUTTON =
  "grid h-7 w-7 flex-none place-items-center rounded-md text-faint hover:bg-surface-2 hover:text-foreground focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring disabled:pointer-events-none disabled:opacity-45";

/** La conversazione, o ciò che manca per averne una. */
function Body({ view }: { view: AssistantView }) {
  if (!view.enabled || view.agent === null) return <AssistantConsent agent={view.agent} />;
  return (
    <>
      <AssistantConversation view={view} />
      <VoiceBar />
      <AssistantComposer phase={view.phase} />
    </>
  );
}

/**
 * Il pannello dell'assistente, a destra dell'area principale: le toglie spazio ma non la copre, quindi si lavora con
 * entrambi. Esc ferma la voce o la risposta; se non ce n'è una, chiude il pannello.
 */
function Panel() {
  const view = useStore(assistantStore, (s) => s.view);
  const loadError = useStore(assistantStore, (s) => s.loadError);
  const voice = useStore(voiceStore, (s) => s.phase);
  // Letto al primo render: gli effetti dei figli hanno gia' spostato la tastiera sul campo.
  const [returnTo] = useState(() => document.activeElement);

  // Chiudendo il pannello la tastiera torna a chi l'aveva prima.
  useEffect(
    () => () => {
      if (returnTo instanceof HTMLElement && returnTo.isConnected) returnTo.focus();
    },
    [returnTo],
  );

  const onKeyDown = (e: KeyboardEvent) => {
    if (e.key !== "Escape" || e.nativeEvent.isComposing) return;
    e.preventDefault();
    if (voice === "speaking") interruptVoice();
    else if (view && isAnswering(view.phase)) interruptAssistant();
    else closeAssistant();
  };

  return (
    <aside
      aria-label="Assistente"
      onKeyDown={onKeyDown}
      className="flex w-[380px] max-w-[45vw] flex-none flex-col border-l bg-base"
    >
      <header className="flex h-11 flex-none items-center gap-1 border-b pl-4 pr-2">
        <h2 className="text-[13px] font-semibold">Assistente</h2>
        {view?.agent && <span className="min-w-0 truncate text-[11.5px] text-faint">con {view.agent}</span>}
        <span className="flex-1" />
        <button
          type="button"
          aria-label="Nuova conversazione"
          title="Nuova conversazione"
          disabled={!view?.enabled}
          onClick={renewAssistant}
          className={ICON_BUTTON}
        >
          <MessageSquarePlus className="h-4 w-4" aria-hidden="true" />
        </button>
        <button
          type="button"
          aria-label="Chiudi l'assistente"
          title="Chiudi (Ctrl+Maiusc+A)"
          onClick={closeAssistant}
          className={ICON_BUTTON}
        >
          <X className="h-4 w-4" aria-hidden="true" />
        </button>
      </header>
      <p role="status" className="sr-only">
        {/* Durante la conversazione a voce lo dice già la voce: due insieme non si capiscono. */}
        {view && voice === "off" ? announcement(view.items) : ""}
      </p>
      {view && <Body view={view} />}
      {!view && (
        <div className="flex flex-col items-start gap-2 p-4 text-[12.5px] text-muted-foreground">
          {loadError === null ? (
            <p role="status">Caricamento…</p>
          ) : (
            <>
              <p role="alert">{loadError}</p>
              <Button size="sm" variant="outline" onClick={refreshAssistant}>
                Riprova
              </Button>
            </>
          )}
        </div>
      )}
    </aside>
  );
}

export default function AssistantPanel() {
  const open = useStore(assistantStore, (s) => s.open);
  return open ? <Panel /> : null;
}
