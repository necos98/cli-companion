// La richiesta che l'utente può decidere a voce: vale solo dopo che l'app ne ha letto ogni frase fino in fondo, e si
// conferma solo se quelle frasi dicono tutto ciò che il pannello mostra. Una alla volta.

import type { AssistantItem } from "../../bindings/AssistantItem.ts";
import type { Decision } from "./hearing.ts";
import { readsWhole, requestSpeech } from "./reader.ts";
import type { Utterance } from "./speechQueue.ts";
import { REQUEST_PARTLY_READ, REQUEST_UNREAD } from "./texts.ts";

type RequestItem = Extract<AssistantItem, { kind: "request" }>;

interface Reading {
  id: string;
  /** Le frasi dicono tutta la richiesta; se no l'ultima è `REQUEST_PARTLY_READ`. */
  whole: boolean;
  /** Frasi non ancora lette fino in fondo. */
  left: number;
  failed: boolean;
}

/** Di una richiesta che non si può dire tutta manca al più l'avviso finale: il resto non serve rileggerlo. */
const onlyNoticeLeft = ({ whole, failed, left }: Reading): boolean => !whole && !failed && left <= 1;

/** `show`: un avviso da mostrare nel pannello. */
export function createConfirmation(say: (utterance: Utterance) => void, show: (notice: string) => void) {
  let current: Reading | null = null;

  /** Un avviso si vede e si sente; se la voce non riesce, resta scritto. */
  function warn(notice: string, onRead?: () => void): void {
    const tell = () => show(notice);
    tell();
    say({ text: notice, onRead, onFailed: tell });
  }

  return {
    /** Legge la richiesta; da quando ha finito si può rispondere. */
    read(item: RequestItem): void {
      const sentences = requestSpeech(item.request);
      const whole = readsWhole(item.request);
      const reading: Reading = { id: item.id, whole, left: sentences.length, failed: false };
      current = reading;
      if (!whole) show(REQUEST_PARTLY_READ);
      for (const text of sentences) {
        say({
          text,
          onRead: () => {
            reading.left -= 1;
            // Durante la lettura un altro avviso può averne preso il posto.
            if (reading.left === 0 && !whole) show(REQUEST_PARTLY_READ);
          },
          onFailed: () => {
            reading.failed = true;
            // Le altre frasi non si leggono più.
            warn(REQUEST_UNREAD);
          },
          obsolete: () => reading.failed,
        });
      }
    },
    /** La richiesta in lettura, già letta, o che non si è potuta leggere: da sola non si rilegge. */
    current: (): string | null => current?.id ?? null,
    /** La richiesta che `decision`, detta adesso, decide. */
    answerable: (decision: Decision): string | null =>
      current?.left === 0 && (current.whole || decision === "cancel") ? current.id : null,
    /** Ripete solo l'avviso, se la richiesta `id` non si può dire tutta e il resto si è già sentito; dice se l'ha fatto. */
    remind(id: string): boolean {
      const reading = current;
      if (reading?.id !== id || !onlyNoticeLeft(reading)) return false;
      warn(REQUEST_PARTLY_READ, () => (reading.left = 0));
      return true;
    },
    /** La voce è stata zittita: una richiesta letta a metà si rileggerà. */
    hushed(): void {
      if (current && current.left > 0 && !onlyNoticeLeft(current)) current = null;
    },
    /** La prossima volta si rilegge da capo. */
    forget(): void {
      current = null;
    },
  };
}
