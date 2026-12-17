import { chatDrafts } from "../../lib/chatDrafts";
import { botWarningsText, launchBotId } from "../../lib/botLaunch";
import { report } from "../../lib/errors";
import { noticeStore } from "../../lib/notices";
import { api } from "../../lib/tauri";
import { tabsStore } from "../../stores/tabs";
import { workspacesStore } from "../../stores/workspaces";
import { stageAgentTab } from "./tabs";

const launches = new Map<string, (error?: unknown) => void>();

/** Completes the first launch after the command reaches the terminal. */
export function settleChatLaunch(tabId: string, error?: unknown): boolean {
  const settle = launches.get(tabId);
  if (!settle) return false;
  launches.delete(tabId);
  settle(error);
  return true;
}

export async function launchChatDraft(tabId: string): Promise<void> {
  const tab = tabsStore.get(tabId);
  if (!tab?.pendingLaunch || !tab.agentId) return;
  const workspace = workspacesStore.get(tab.workspaceId);
  if (!workspace) throw new Error("Workspace non trovato.");
  const { model, effort } = chatDrafts.get(tabId);
  const botId = launchBotId(tab.launchId);
  const botLaunch = botId ? await api.botInteractiveLaunch(workspace.id, botId, tabId, { model, effort }) : null;
  if (botLaunch) {
    if (botLaunch.agent_id !== tab.agentId) {
      throw new Error("L'agente del Bot è cambiato. Apri una nuova chat per usare la configurazione aggiornata.");
    }
    const warning = botWarningsText(botLaunch);
    if (warning !== null) noticeStore.push({ key: "launch:bot-warnings", level: "warning", text: warning });
  }
  if (!botId) await stageAgentTab(workspace, tab.agentId, tabId);
  const launch = botLaunch ?? (await api.chatInteractiveCommand(tab.agentId, { model, effort }, tabId));
  if (!launch.command.trim()) throw new Error("Il comando per avviare la chat è vuoto.");
  if (!tabsStore.get(tabId)) throw new Error("Il tab è stato chiuso.");
  await api.chatSetView(tabId, true).catch((e) => report("cambio di vista della chat", e));
  if (!tabsStore.get(tabId)) {
    void api.chatSetView(tabId, false).catch((e) => report("cambio di vista della chat", e));
    throw new Error("Il tab è stato chiuso.");
  }
  await new Promise<void>((resolve, reject) => {
    const unsubscribe = tabsStore.subscribe(() => {
      if (!tabsStore.get(tabId)) settleChatLaunch(tabId, new Error("Il tab è stato chiuso."));
    });
    launches.set(tabId, (error) => {
      unsubscribe();
      if (error !== undefined) {
        void api.chatSetView(tabId, false).catch((e) => report("cambio di vista della chat", e));
      }
      tabsStore.updateTab(tabId, {
        pendingLaunch: error !== undefined,
        starting: false,
        awaitingFirstMessage: error === undefined,
        launchSettings: error === undefined && (model || effort) ? { model, effort } : undefined,
      });
      if (error === undefined) resolve();
      else reject(error);
    });
    tabsStore.updateTab(tabId, {
      command: launch.restore_command,
      startCommand: launch.command,
      starting: true,
    });
  });
}
