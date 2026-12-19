// Quale delle richieste aperte tocca adesso: quella da leggere, e quella a cui si riferisce una parola dell'utente. Le
// richieste chieste dall'utente si rileggono finché non le decide; un annuncio si legge da solo una volta, poi solo se
// l'utente prova a deciderlo. Puro, con memoria di ciò che è già stato annunciato.

import type { AssistantItem } from "../../bindings/AssistantItem.ts";

export type RequestItem = Extract<AssistantItem, { kind: "request" }>;

/** Le richieste che aspettano l'utente, dalla più vecchia. */
export const openRequests = (items: readonly AssistantItem[]): RequestItem[] =>
  items.filter((item): item is RequestItem => item.kind === "request" && item.state === "open");

/** Comincia da `items`: un annuncio che c'è già è di un'altra conversazione a voce. */
export function createRequestOrder(items: readonly AssistantItem[]) {
  /** Annunci di cui si è cominciata la lettura: da soli non si rileggono. */
  const told = new Set(
    openRequests(items)
      .filter((item) => item.announced)
      .map((item) => item.id),
  );
  /** Annuncio che l'utente ha provato a decidere senza averlo appena sentito: va riletto. */
  let recalled: string | null = null;

  const nextToRead = (open: readonly RequestItem[]): RequestItem | undefined =>
    open.find(({ id }) => !told.has(id) || id === recalled);

  return {
    /** La prima richiesta da leggere. */
    next: (items: readonly AssistantItem[]): RequestItem | undefined => nextToRead(openRequests(items)),
    /** La richiesta a cui si riferisce «conferma» o «annulla»; `current`: quella in lettura o già letta. */
    addressed(items: readonly AssistantItem[], current: string | null): RequestItem | undefined {
      const open = openRequests(items);
      return open.find(({ id }) => id === current) ?? nextToRead(open) ?? open[0];
    },
    /** Si comincia a leggerla. */
    reading({ id, announced }: RequestItem): void {
      if (announced) told.add(id);
      recalled = null;
    },
    /** L'utente vuole deciderla: va letta, anche se è un annuncio già sentito. */
    recall(id: string): void {
      recalled = id;
    },
    /** L'utente parla d'altro. */
    moveOn(): void {
      recalled = null;
    },
    /** Un annuncio chiuso prima che l'utente ne sentisse parlare non ha un esito da raccontare. */
    neverTold: (item: AssistantItem): boolean => item.kind === "request" && item.announced && !told.has(item.id),
  };
}
