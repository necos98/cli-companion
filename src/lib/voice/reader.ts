// Cosa leggere a voce della conversazione: ciò che cambia da quando si ascolta, una volta sola. Puro, con memoria di ciò
// che è già stato detto.

import type { AssistantItem } from "../../bindings/AssistantItem.ts";
import type { AssistantRequest } from "../../bindings/AssistantRequest.ts";
import { requestOutcome } from "../assistant.ts";
import { splitSentences } from "./sentences.ts";
import { speakable } from "./speakable.ts";

/** Si dice al primo strumento usato, se la risposta non ha ancora detto nulla: l'attesa non resta muta. */
export const CHECKING = "Controllo subito.";
/** Contenuto letto di una richiesta; il resto si vede nel pannello. */
const CONTENT_MAX = 700;

/** Il testo da leggere di una richiesta: destinatario e contenuto, poi le due parole che valgono. */
export function requestSpeech(request: AssistantRequest): string[] {
  const part = (label: string, text: string | null): string[] => {
    const spoken = speakable(text ?? "");
    if (spoken === "") return [];
    const cut = spoken.length > CONTENT_MAX;
    const read = cut ? `${spoken.slice(0, CONTENT_MAX)}… Il resto è nel pannello.` : spoken;
    return splitSentences(`${label}: ${read}`, 0, true).sentences;
  };
  return [
    `Da confermare. ${speakable(request.title)}. Destinatario: ${speakable(request.recipient)}.`,
    ...part("Risponde a", request.context),
    ...part("Contenuto", request.content),
    "Di' conferma, oppure annulla.",
  ];
}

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
