// Le risposte che l'utente sta preparando nelle schede di domanda. In memoria e fuori dal
// componente: la lista della chat smonta le schede che escono dalla vista, e un cambio di
// vista non deve buttare cio' che si e' scritto. Si dimenticano con l'invio e con il tab.

import { createStore } from "../lib/store.ts";
import type { QuestionDraft } from "../lib/chatQuestions.ts";

export type QuestionDraftsState = Readonly<Record<string, QuestionDraft>>;

const SEPARATOR = "\n";

/** La voce della domanda `id` (di una chat, o di un worker) nell'ambito `scope` (il tab, il workspace). */
export const draftKey = (scope: string, id: string): string => `${scope}${SEPARATOR}${id}`;

function without(s: QuestionDraftsState, drop: (key: string) => boolean): QuestionDraftsState {
  const kept = Object.entries(s).filter(([key]) => !drop(key));
  return kept.length === Object.keys(s).length ? s : Object.fromEntries(kept);
}

export function createQuestionDraftsStore() {
  const store = createStore<QuestionDraftsState>({});
  return {
    ...store,
    write: (key: string, draft: QuestionDraft) => store.update((s) => ({ ...s, [key]: draft })),
    forget: (key: string) => store.update((s) => without(s, (k) => k === key)),
    forgetScope: (scope: string) => store.update((s) => without(s, (k) => k.startsWith(scope + SEPARATOR))),
  };
}

export const questionDraftsStore = createQuestionDraftsStore();
