// Le sessioni aperte che si possono guidare da fuori (Telegram), con titolo e stato come li mostra
// l'app. Logica pura: il backend non conosce né i titoli né i toni, quindi li riceve da qui.

import type { OpenSession } from "../bindings/OpenSession.ts";
import type { ChatItem } from "../bindings/ChatItem.ts";
import type { AgentProfile } from "../bindings/AgentProfile.ts";
import type { CommandProfileLike } from "../lib/agents.ts";
import { tabAgentId } from "../lib/agents.ts";
import { awaitsTerminalAnswer, chatAvailable } from "../lib/chat.ts";
import { isStartupWaiting } from "../lib/chatStartup.ts";
import { firstPromptTitle, sessionTitle } from "../lib/chatSession.ts";
import type { LayoutState } from "../lib/layout.ts";
import type { BuiltinLaunch, Workspace } from "../lib/tauri.ts";
import { allSessions, launchNameOf } from "./selectors.ts";
import type { RuntimeState } from "./tabRuntime.ts";
import type { TabsState } from "./tabs.ts";

export interface OpenSessionsSources {
  layout: LayoutState;
  tabs: TabsState;
  runtime: RuntimeState;
  /** I workspace mostrati, nell'ordine della sidebar. */
  workspaces: readonly Workspace[];
  builtins: BuiltinLaunch[];
  profiles: (CommandProfileLike & Pick<AgentProfile, "agent_id" | "capabilities">)[];
  /** I messaggi già noti della chat del tab. */
  chatItems: (tabId: string) => Iterable<ChatItem>;
}

/** Le sessioni il cui agente ha la chat. Una chat mai avviata non ha ancora un agente a cui scrivere. */
export function openSessions(s: OpenSessionsSources): OpenSession[] {
  const tabByKey = new Map(s.tabs.map((tab) => [tab.key, tab]));
  return allSessions(s.layout, s.tabs, s.runtime, s.workspaces, s.builtins).flatMap((session) => {
    const tab = tabByKey.get(session.key);
    if (!tab || tab.pendingLaunch || tab.starting) return [];
    const rt = s.runtime[tab.key];
    const agentId = tabAgentId({ agent: rt?.agent, startCommand: tab.startCommand }, s.profiles);
    if (agentId === null || !chatAvailable(s.profiles, agentId)) return [];
    const workspace = s.workspaces.find((w) => w.id === tab.workspaceId);
    const title = sessionTitle({
      workerTitle: rt?.automation?.title,
      chatTitle: firstPromptTitle(s.chatItems(tab.key)),
      launchName: launchNameOf(tab, workspace, s.builtins),
      terminalTitle: rt?.title,
      workspaceName: workspace?.name,
    });
    return [
      {
        tab_id: tab.key,
        agent_id: agentId,
        title,
        activity: session.tone,
        awaits_terminal: awaitsTerminalAnswer(rt?.agent) || isStartupWaiting(rt?.startup),
        worker: session.worker,
      },
    ];
  });
}

export interface SessionsPublisherDeps {
  read: () => OpenSession[];
  publish: (sessions: OpenSession[]) => Promise<void>;
  onError: (err: unknown) => void;
  /** Esegue `run` fra poco; ritorna come annullarlo. */
  later: (run: () => void) => () => void;
}

/**
 * Pubblica l'elenco quando cambia davvero. I cambiamenti ravvicinati partono insieme, ma
 * un flusso continuo (una risposta che cresce) non rimanda la pubblicazione all'infinito.
 */
export function createSessionsPublisher(deps: SessionsPublisherDeps) {
  let published: string | null = null;
  let cancel: (() => void) | null = null;

  const flush = () => {
    cancel = null;
    const sessions = deps.read();
    const next = JSON.stringify(sessions);
    if (next === published) return;
    published = next;
    deps.publish(sessions).catch((err) => {
      // Il prossimo cambiamento riprova.
      if (published === next) published = null;
      deps.onError(err);
    });
  };

  return {
    changed: () => {
      cancel ??= deps.later(flush);
    },
    stop: () => {
      cancel?.();
      cancel = null;
    },
  };
}
