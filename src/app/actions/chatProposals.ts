import { tabAgentId } from "../../lib/agents";
import { chatAvailable } from "../../lib/chat";
import { createStore } from "../../lib/store";
import { configStore } from "../../stores/config";
import { runtimeStore } from "../../stores/tabRuntime";
import { tabsStore } from "../../stores/tabs";
import { choosePaneView } from "./chat";
import { focusTerminal } from "./view";

export const chatProposalFocus = createStore<{ tabId: string; proposalId: string } | null>(null);

/** Da Inbox o da una notifica, apri la chat d'origine sulla scheda della proposta. */
export function focusChatProposal(tabId: string, proposalId: string): boolean {
  const tab = tabsStore.get(tabId);
  if (!tab) return false;
  const profiles = configStore.getState().agentProfiles;
  const agentId = tab.pendingLaunch
    ? (tab.agentId ?? null)
    : tabAgentId({ agent: runtimeStore.getState()[tabId]?.agent, startCommand: tab.startCommand }, profiles);
  if (!chatAvailable(profiles, agentId)) return false;
  chatProposalFocus.set({ tabId, proposalId });
  choosePaneView(tabId, "chat");
  focusTerminal(tabId);
  return true;
}
