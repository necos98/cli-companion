import { Channel } from "@tauri-apps/api/core";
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
});
