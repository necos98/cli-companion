import { Channel } from "@tauri-apps/api/core";
import { chatDrafts } from "../lib/chatDrafts";
import { composerCarets } from "../lib/composerCaret";
import { createChatKeeper } from "../lib/chatKeeper";
import { report } from "../lib/errors";
import { api } from "../lib/tauri";
import type { ChatEvent } from "../lib/tauri";

/** Le chat dei tab, una per app: sopravvivono ai cambi di vista e ai rimontaggi. */
export const chatKeeper = createChatKeeper({
  open: (tabId, agentId, deliver) => {
    const channel = new Channel<ChatEvent>();
    channel.onmessage = deliver;
    return api.chatOpen(tabId, agentId, channel);
  },
  close: (tabId) => api.chatClose(tabId),
  onError: report,
  // fase 4a: chat. Il tab chiuso dall'utente non serve piu': via la bozza, gli
  // allegati mai inviati (staging) e quelli della sessione.
  forget: async (tabId) => {
    const draft = chatDrafts.forget(tabId);
    composerCarets.forget(tabId);
    const staged = (draft?.attachments ?? []).flatMap((a) => (a.id ? [a.id] : []));
    if (staged.length > 0) await api.attachmentsDiscard(staged);
    await api.attachmentsForgetSession(tabId);
  },
});
