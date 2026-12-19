// La richiesta che l'utente può confermare a voce: vale solo dopo che l'app l'ha letta tutta. Una alla volta.

import type { AssistantItem } from "../../bindings/AssistantItem.ts";
import { requestSpeech } from "./reader.ts";
import type { Utterance } from "./speechQueue.ts";

type RequestItem = Extract<AssistantItem, { kind: "request" }>;

export function createConfirmation(say: (utterance: Utterance) => void) {
  let current: { id: string; read: boolean } | null = null;

  return {
    /** Legge la richiesta; da quando ha finito si può rispondere. */
    read(item: RequestItem): void {
      const reading = { id: item.id, read: false };
      current = reading;
      const sentences = requestSpeech(item.request);
      sentences.forEach((text, i) => {
        const last = i === sentences.length - 1;
        say(last ? { text, onRead: () => (reading.read = true) } : { text });
      });
    },
    /** La richiesta in lettura, o già letta. */
    current: (): string | null => current?.id ?? null,
    /** La richiesta a cui una parola detta adesso si riferisce. */
    answerable: (): string | null => (current?.read ? current.id : null),
    /** La prossima volta si rilegge da capo. */
    forget(): void {
      current = null;
    },
  };
}
