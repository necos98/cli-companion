// Il pannello dell'assistente: la conversazione letta dal backend, se il pannello è aperto e la domanda che si sta
// scrivendo. Nulla va su disco. Funzioni pure + archivio.

import type { AssistantEvent } from "../bindings/AssistantEvent.ts";
import type { AssistantView } from "../bindings/AssistantView.ts";
import { applyEvent } from "../lib/assistant.ts";
import { createStore } from "../lib/store.ts";

export interface AssistantState {
  open: boolean;
  /** `null` finché non si è letta dal backend. */
  view: AssistantView | null;
  /** Ultimo cambiamento annunciato: una lettura più vecchia è già superata. */
  seen: number;
  /** La vista è rimasta indietro e va riletta. */
  stale: boolean;
  /** Perché la lettura non è riuscita. */
  loadError: string | null;
  /** La domanda che l'utente sta scrivendo: resta chiudendo il pannello. */
  draft: string;
}

export const INITIAL_ASSISTANT: AssistantState = {
  open: false,
  view: null,
  seen: 0,
  stale: false,
  loadError: null,
  draft: "",
};

export function viewLoaded(s: AssistantState, view: AssistantView): AssistantState {
  // Nel frattempo gli eventi hanno portato la vista più avanti.
  if (s.view && !s.stale && s.view.seq > view.seq) return s;
  return { ...s, view, loadError: null, stale: view.seq < s.seen };
}

export function eventReceived(s: AssistantState, event: AssistantEvent): AssistantState {
  const seen = Math.max(s.seen, event.seq);
  if (!s.view || s.stale) return { ...s, seen, stale: s.view !== null };
  const view = applyEvent(s.view, event);
  return view ? { ...s, seen, view } : { ...s, seen, stale: true };
}

export function loadFailed(s: AssistantState, loadError: string): AssistantState {
  return { ...s, loadError };
}

export function setOpen(s: AssistantState, open: boolean): AssistantState {
  return s.open === open ? s : { ...s, open };
}

export function setDraft(s: AssistantState, draft: string): AssistantState {
  return s.draft === draft ? s : { ...s, draft };
}

export function createAssistantStore() {
  const store = createStore<AssistantState>(INITIAL_ASSISTANT);
  return {
    ...store,
    viewLoaded: (view: AssistantView) => store.update((s) => viewLoaded(s, view)),
    eventReceived: (event: AssistantEvent) => store.update((s) => eventReceived(s, event)),
    loadFailed: (error: string) => store.update((s) => loadFailed(s, error)),
    setOpen: (open: boolean) => store.update((s) => setOpen(s, open)),
    setDraft: (draft: string) => store.update((s) => setDraft(s, draft)),
  };
}

export const assistantStore = createAssistantStore();
