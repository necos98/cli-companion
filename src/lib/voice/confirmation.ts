// La richiesta che l'utente può confermare a voce: vale solo dopo che l'app ne ha letto ogni frase fino in fondo.
// Una alla volta.

import type { AssistantItem } from "../../bindings/AssistantItem.ts";
import { requestSpeech } from "./reader.ts";
import type { Utterance } from "./speechQueue.ts";

type RequestItem = Extract<AssistantItem, { kind: "request" }>;

interface Reading {
  id: string;
  /** Frasi non ancora lette fino in fondo. */
  left: number;
  failed: boolean;
}

/** `onUnread`: una frase non si è potuta leggere, e le altre non si leggono più. */
export function createConfirmation(say: (utterance: Utterance) => void, onUnread: () => void) {
  let current: Reading | null = null;

  return {
    /** Legge la richiesta; da quando ha finito si può rispondere. */
    read(item: RequestItem): void {
      const sentences = requestSpeech(item.request);
      const reading: Reading = { id: item.id, left: sentences.length, failed: false };
      current = reading;
      for (const text of sentences) {
        say({
          text,
          onRead: () => (reading.left -= 1),
          onFailed: () => {
            reading.failed = true;
            onUnread();
          },
          obsolete: () => reading.failed,
        });
      }
    },
    /** La richiesta in lettura, già letta, o che non si è potuta leggere: da sola non si rilegge. */
    current: (): string | null => current?.id ?? null,
    /** La richiesta a cui una parola detta adesso si riferisce. */
    answerable: (): string | null => (current?.left === 0 ? current.id : null),
    /** La prossima volta si rilegge da capo. */
    forget(): void {
      current = null;
    },
  };
}
