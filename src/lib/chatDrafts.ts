// fase 4a: chat. Cio' che il composer di un tab ricorda fra un montaggio e
// l'altro (passando al terminale e tornando): la bozza, gli allegati non
// ancora inviati, il modello e il ragionamento scelti nella sessione. In
// memoria, per tab; si dimentica con il tab. Puro.

import type { ComposerAttachment } from "./chatAttachments.ts";
import type { PermissionMode } from "../bindings/PermissionMode.ts";

export interface ComposerDraft {
  mode?: PermissionMode;
  text: string;
  attachments: ComposerAttachment[];
  /** Modello scelto dalla chat in questa sessione; null = quello con cui e' partita. */
  model: string | null;
  /** Livello di ragionamento scelto (nel vocabolario dell'agente); null = quello con cui e' partita. */
  effort: string | null;
}

export const EMPTY_DRAFT: ComposerDraft = { text: "", attachments: [], model: null, effort: null };

export interface ChatDrafts {
  get: (tabId: string) => ComposerDraft;
  /** Aggiorna la bozza del tab; una bozza tornata vuota non lascia voci. */
  update: (tabId: string, change: (draft: ComposerDraft) => ComposerDraft) => ComposerDraft;
  forget: (tabId: string) => ComposerDraft | undefined;
  /** Avvisa a ogni cambiamento: un composer montato mostra anche ciò che scrive la dettatura. */
  subscribe: (listener: () => void) => () => void;
}

const isEmpty = (d: ComposerDraft) => d.text === "" && d.attachments.length === 0 && !d.model && !d.effort && !d.mode;

/**
 * Il testo che resta dopo l'invio di `sent`: di norma nulla. Ciò che la dettatura
 * ha aggiunto in fondo durante l'invio resta da inviare.
 */
export function textAfterSend(text: string, sent: string): string {
  return text.startsWith(sent) ? text.slice(sent.length).trimStart() : text;
}

export function createChatDrafts(): ChatDrafts {
  const drafts = new Map<string, ComposerDraft>();
  const listeners = new Set<() => void>();
  const notify = () => {
    for (const listener of [...listeners]) listener();
  };
  return {
    get: (tabId) => drafts.get(tabId) ?? EMPTY_DRAFT,
    update: (tabId, change) => {
      const next = change(drafts.get(tabId) ?? EMPTY_DRAFT);
      if (isEmpty(next)) drafts.delete(tabId);
      else drafts.set(tabId, next);
      notify();
      return next;
    },
    forget: (tabId) => {
      const last = drafts.get(tabId);
      drafts.delete(tabId);
      notify();
      return last;
    },
    subscribe: (listener) => {
      listeners.add(listener);
      return () => void listeners.delete(listener);
    },
  };
}

/** Le bozze dei composer dell'app. */
export const chatDrafts = createChatDrafts();
