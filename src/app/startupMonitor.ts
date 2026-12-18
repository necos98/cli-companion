import { createStartupMonitor } from "../lib/chatStartup";
import { tabAgentId } from "../lib/agents";
import { chatAvailable } from "../lib/chat";
import { report } from "../lib/errors";
import { api } from "../lib/tauri";
import { paneHandles } from "../lib/terminalScreen";
import { configStore } from "../stores/config";
import { runtimeStore } from "../stores/tabRuntime";
import { tabsStore } from "../stores/tabs";
import { chatKeeper } from "./chatKeeper";

/** Gli avvii in corso delle sessioni con la chat, in qualunque vista siano. */
export const startupMonitor = createStartupMonitor({
  screen: (tabId) => paneHandles.of(tabId).screen?.() ?? null,
  probe: (tabId, agentId, screen) => api.chatStartup(tabId, agentId, screen),
  chatOpen: (tabId) => chatKeeper.get(tabId).status === "ready",
  publish: (tabId, notice) => runtimeStore.setStartup(tabId, notice),
  onError: (err) => report("osservazione dell'avvio dell'agente", err),
  later: (run, ms) => {
    const timer = setTimeout(run, ms);
    return () => clearTimeout(timer);
  },
});

/** L'agente con la chat lanciato nel tab, o null. */
export function launchedChatAgent(tabId: string): string | null {
  const tab = tabsStore.get(tabId);
  if (!tab) return null;
  const { agentProfiles } = configStore.getState();
  const runtime = runtimeStore.get(tabId);
  const agentId =
    runtime?.automation?.agentId ??
    tab.agentId ??
    tabAgentId({ agent: runtime?.agent, startCommand: tab.startCommand }, agentProfiles);
  return chatAvailable(agentProfiles, agentId) ? agentId : null;
}

/** Il comando di avvio del tab e' arrivato nel suo terminale. */
export function onLaunched(tabId: string): void {
  const agentId = launchedChatAgent(tabId);
  if (agentId !== null) startupMonitor.watch(tabId, agentId);
}
