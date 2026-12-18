// Tiene aggiornato nel backend l'elenco delle sessioni aperte, per chi le guida da Telegram.

import { report } from "../lib/errors";
import { api } from "../lib/tauri";
import { configStore } from "../stores/config";
import { layoutStore } from "../stores/layout";
import { createSessionsPublisher, openSessions } from "../stores/openSessions";
import { runtimeStore } from "../stores/tabRuntime";
import { tabsStore } from "../stores/tabs";
import { visibleWorkspaces, workspacesStore } from "../stores/workspaces";
import { chatKeeper } from "./chatKeeper";

/** Quanto si raccolgono i cambiamenti prima di pubblicarli. */
const BATCH_MS = 250;

function* chatItems(tabId: string) {
  const { order, byId } = chatKeeper.get(tabId).chat;
  for (const id of order) {
    const item = byId[id];
    if (item) yield item;
  }
}

const read = () => {
  const { builtinLaunches, agentProfiles } = configStore.getState();
  return openSessions({
    layout: layoutStore.getState().layout,
    tabs: tabsStore.getState(),
    runtime: runtimeStore.getState(),
    workspaces: visibleWorkspaces(workspacesStore.getState()),
    builtins: builtinLaunches,
    profiles: agentProfiles,
    chatItems,
  });
};

/** Pubblica le sessioni adesso e a ogni cambiamento, finché non si chiama la funzione restituita. */
export function watchOpenSessions(): () => void {
  const publisher = createSessionsPublisher({
    read,
    publish: api.chatSessionsPublish,
    onError: (err) => report("elenco delle sessioni aperte", err),
    later: (run) => {
      const timer = setTimeout(run, BATCH_MS);
      return () => clearTimeout(timer);
    },
  });

  // Il titolo di una sessione è il primo messaggio della sua chat, che non sta negli archivi.
  const chats = new Map<string, () => void>();
  const followChats = () => {
    const open = new Set(tabsStore.getState().map((tab) => tab.key));
    for (const [tabId, off] of chats) {
      if (open.has(tabId)) continue;
      off();
      chats.delete(tabId);
    }
    for (const tabId of open) {
      if (!chats.has(tabId)) chats.set(tabId, chatKeeper.observe(tabId, publisher.changed));
    }
  };

  const stores = [layoutStore, tabsStore, runtimeStore, workspacesStore, configStore];
  const offs = [tabsStore.subscribe(followChats), ...stores.map((store) => store.subscribe(publisher.changed))];
  followChats();
  publisher.changed();
  return () => {
    publisher.stop();
    [...offs, ...chats.values()].forEach((off) => off());
  };
}
