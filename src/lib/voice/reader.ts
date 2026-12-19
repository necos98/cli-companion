// Cosa leggere a voce della conversazione: ciò che cambia da quando si ascolta, una volta sola. Puro, con memoria di ciò
// che è già stato detto.

import type { AssistantItem } from "../../bindings/AssistantItem.ts";
import type { AssistantRequest } from "../../bindings/AssistantRequest.ts";
import { requestOutcome } from "../assistant.ts";
import { proposalReading } from "./proposal.ts";
import { splitSentences } from "./sentences.ts";
import { speakable, toSpeech } from "./speakable.ts";
import type { Speech } from "./speakable.ts";
import { REQUEST_PARTLY_READ } from "./texts.ts";

/** Si dice al primo strumento usato, se la risposta non ha ancora detto nulla: l'attesa non resta muta. */
export const CHECKING = "Controllo subito.";
/** Contenuto letto di una richiesta; il resto si vede nel pannello. */
const CONTENT_MAX = 700;

const CONFIRM_OR_CANCEL = "Di' conferma, oppure annulla.";

/** Un testo che può essere lungo: se ne legge al più `CONTENT_MAX`. */
function clipped(text: string | null): Speech {
  const speech = toSpeech(text ?? "");
  if (speech.text.length <= CONTENT_MAX) return speech;
  return { text: `${speech.text.slice(0, CONTENT_MAX)}… Il resto è nel pannello.`, whole: false };
}

/** Cosa si legge di una richiesta, senza l'invito finale, e se dopo averlo sentito si può confermare a voce. */
interface RequestReading {
  sentences: string[];
  whole: boolean;
}

/** Destinatario e contenuto: si conferma a voce solo se la lettura dice tutto ciò che il pannello mostra. */
function exactReading(request: AssistantRequest): RequestReading {
  const title = toSpeech(request.title);
  const recipient = toSpeech(request.recipient);
  const context = clipped(request.context);
  const content = clipped(request.content);
  const part = (label: string, { text }: Speech): string[] =>
    text === "" ? [] : splitSentences(`${label}: ${text}`, 0, true).sentences;
  const heading = ["Da confermare."];
  if (title.text !== "") heading.push(`${title.text}.`);
  if (recipient.text !== "") heading.push(`Destinatario: ${recipient.text}.`);
  return {
    sentences: [heading.join(" "), ...part("Risponde a", context), ...part("Contenuto", content)],
    whole: [title, recipient, context, content].every(({ whole }) => whole),
  };
}

/** Le frasi di una richiesta, poi le parole che valgono; `whole`: fra queste c'è "conferma". */
export function readRequest(request: AssistantRequest): RequestReading {
  const tasks = request.proposed_tasks;
  const { sentences, whole } = tasks ? proposalReading(request, tasks) : exactReading(request);
  return { sentences: [...sentences, whole ? CONFIRM_OR_CANCEL : REQUEST_PARTLY_READ], whole };
}

/** Il testo da leggere di una richiesta. */
export const requestSpeech = (request: AssistantRequest): string[] => readRequest(request).sentences;

const REQUEST_OVER = new Set(["done", "failed", "cancelled", "expired", "outdated"]);

/** Comincia da `items`: ciò che c'è già non si legge. */
export function createReader(items: readonly AssistantItem[]) {
  /** Quanto di ogni risposta è già stato passato alla voce. */
  const read = new Map<string, number>();
  const settled = new Set<string>();
  /** Nella domanda in corso non si è ancora detto nulla. */
  let silent = true;

  for (const item of items) {
    if (item.kind === "answer") read.set(item.id, item.text.length);
    else if (item.kind !== "request" || REQUEST_OVER.has(item.state)) settled.add(item.id);
  }

  const once = (id: string, text: string): string[] => {
    if (settled.has(id)) return [];
    settled.add(id);
    return [text];
  };

  function news(item: AssistantItem): string[] {
    switch (item.kind) {
      case "user":
        if (once(item.id, "").length > 0) silent = true;
        return [];
      case "answer": {
        const { sentences, next } = splitSentences(item.text, read.get(item.id) ?? 0, !item.streaming);
        read.set(item.id, next);
        return sentences;
      }
      case "action":
        return once(item.id, silent ? CHECKING : "");
      case "problem":
        return once(item.id, item.text);
      case "request":
        return REQUEST_OVER.has(item.state) ? once(item.id, requestOutcome(item) ?? "") : [];
      case "interrupted":
        return [];
    }
  }

  return {
    /** Le frasi nuove da leggere, già adatte alla voce. */
    news(items: readonly AssistantItem[]): string[] {
      const out: string[] = [];
      for (const item of items) {
        const spoken = news(item)
          .map(speakable)
          .filter((text) => text !== "");
        if (spoken.length > 0) silent = false;
        out.push(...spoken);
      }
      return out;
    },
  };
}

export type Reader = ReturnType<typeof createReader>;

/** La prima richiesta che aspetta l'utente. */
export function openRequest(items: readonly AssistantItem[]) {
  return items.find((item) => item.kind === "request" && item.state === "open") as
    Extract<AssistantItem, { kind: "request" }> | undefined;
}
