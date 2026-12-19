// La conversazione con l'assistente come la mostra il pannello: i cambiamenti del backend applicati in ordine,
// i testi e ciò che un lettore di schermo annuncia. Puro, importabile dall'app e dai test.

import type { AssistantEvent } from "../bindings/AssistantEvent.ts";
import type { AssistantItem } from "../bindings/AssistantItem.ts";
import type { AssistantLaunchPlan } from "../bindings/AssistantLaunchPlan.ts";
import type { AssistantPhase } from "../bindings/AssistantPhase.ts";
import type { AssistantRequestState } from "../bindings/AssistantRequestState.ts";
import type { AssistantView } from "../bindings/AssistantView.ts";
import type { AssistantWaitingItem } from "../bindings/AssistantWaitingItem.ts";
import type { InboxItem } from "./inbox.ts";

/** Voci di "In attesa di te" che l'assistente legge: il totale lo sa comunque. */
export const WAITING_MAX = 60;

/** Caratteri di una domanda (`QUESTION_MAX` del backend). */
export const QUESTION_MAX = 4000;

/** Domande proposte quando la conversazione è vuota. */
export const EXAMPLES: readonly string[] = [
  "Cosa mi sta aspettando?",
  "Com'è andato l'ultimo task?",
  "Quali sessioni sono al lavoro?",
];

type Change = AssistantEvent["change"];
type Conversation = Pick<AssistantView, "enabled" | "phase" | "items">;

function changed(view: Conversation, change: Change): Conversation {
  switch (change.kind) {
    case "reset":
      return { enabled: change.enabled, phase: "idle", items: [] };
    case "phase":
      return { ...view, phase: change.phase };
    case "item": {
      const known = view.items.some((item) => item.id === change.item.id);
      const items = known
        ? view.items.map((item) => (item.id === change.item.id ? change.item : item))
        : [...view.items, change.item];
      return { ...view, items };
    }
    case "text":
      return {
        ...view,
        items: view.items.map((item) =>
          item.kind === "answer" && item.id === change.id ? { ...item, text: item.text + change.delta } : item,
        ),
      };
    case "dropped":
      return { ...view, items: view.items.filter((item) => item.id !== change.id) };
  }
}

/**
 * Applica un evento. `null`: ne manca uno prima di questo e la vista va riletta. Uno già compreso nella vista
 * non cambia nulla.
 */
export function applyEvent(view: AssistantView, event: AssistantEvent): AssistantView | null {
  if (event.seq <= view.seq) return view;
  if (event.seq !== view.seq + 1) return null;
  return { ...view, ...changed(view, event.change), seq: event.seq };
}

/** L'assistente sta rispondendo, o si sta fermando: non si può fare un'altra domanda. */
export const isAnswering = (phase: AssistantPhase): boolean => phase === "thinking" || phase === "stopping";

const PHASE_TEXT: Record<AssistantPhase, string | null> = {
  idle: null,
  starting: "Si prepara…",
  thinking: "Sta pensando…",
  stopping: "Si ferma…",
};

const lastOf = (items: readonly AssistantItem[]): AssistantItem | undefined => items[items.length - 1];

/** Cosa sta facendo, finché non lo dice già un elemento della conversazione (una risposta che cresce, un'azione). */
export function phaseText(view: Pick<AssistantView, "phase" | "items">): string | null {
  const last = lastOf(view.items);
  const visible = (last?.kind === "answer" && last.streaming) || (last?.kind === "action" && last.state === "running");
  return visible ? null : PHASE_TEXT[view.phase];
}

const REQUEST_STATE_TEXT: Record<Exclude<AssistantRequestState, "open">, string> = {
  running: "In corso…",
  done: "Fatto.",
  failed: "Non riuscito.",
  cancelled: "Annullata: non è stato fatto nulla.",
  expired: "Scaduta: non è stato fatto nulla.",
  outdated: "Non più valida: non è stato fatto nulla.",
};

type RequestItem = Extract<AssistantItem, { kind: "request" }>;

/** Com'è finita una richiesta; `null` se aspetta ancora l'utente. */
export function requestOutcome(item: Pick<RequestItem, "state" | "outcome">): string | null {
  return item.state === "open" ? null : (item.outcome ?? REQUEST_STATE_TEXT[item.state]);
}

/** Cosa annuncia un lettore di schermo: solo ciò che è finito o aspetta l'utente, mai i pezzi di una risposta. */
export function announcement(items: readonly AssistantItem[]): string {
  const last = lastOf(items);
  switch (last?.kind) {
    case "answer":
      return last.streaming ? "" : last.text;
    case "request": {
      // L'esito lo annuncia la sua scheda, che puo' non essere l'ultima.
      const { title, recipient } = last.request;
      return last.state === "open" ? `Da confermare. ${title}: ${recipient}.` : "";
    }
    case "action":
      return last.state === "failed" ? `${last.label}: ${last.detail ?? "non riuscito"}` : "";
    case "problem":
      return last.text;
    case "interrupted":
      return "Risposta interrotta.";
    default:
      return "";
  }
}

/** Le voci di "In attesa di te" come le legge l'assistente. */
export function waitingItems(
  items: readonly InboxItem[],
  workspaces: readonly { id: string; name: string }[],
): AssistantWaitingItem[] {
  const names = new Map(workspaces.map((ws) => [ws.id, ws.name]));
  return items.slice(0, WAITING_MAX).map((item) => ({
    label: item.label,
    workspace: names.get(item.workspaceId) ?? "",
    title: item.title,
    detail: item.subtitle,
    task_id: item.taskId,
    session_id: item.sessionKey,
    proposal_id: item.source.kind === "task-proposal" ? item.source.proposal.id : null,
  }));
}

/** L'avvio è ancora quello che l'utente ha letto prima di confermare. */
export function samePlan(a: AssistantLaunchPlan, b: AssistantLaunchPlan): boolean {
  return a.launch_id === b.launch_id && a.label === b.label && a.takes_message === b.takes_message;
}
