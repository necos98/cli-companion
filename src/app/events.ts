// Gestori degli eventi del backend (`agent-event`, `notification-activated`,
// `automation-*`, `user-replied`). Registrati una volta sola da `hooks/useAppEvents.ts`: lo
// stato lo leggono dagli archivi con `getState()`, non da copie.

import { api } from "../lib/tauri";
import type { AgentEvent, AutomationClose, AutomationSpawn, AutomationTabInfo } from "../lib/tauri";
import { report } from "../lib/errors";
import { notificationBody, shouldSystemNotify, soundForEvent } from "../lib/agents";
import { awaitsTerminalAnswer } from "../lib/chat";
import { openTabBackground } from "../lib/layout";
import { playAttention, playDing } from "../lib/notifySound";
import { notifyIfUnfocused } from "../lib/systemNotify";
import { boardsStore } from "../stores/boards";
import { projectsStore } from "../stores/project";
import { proposalSummary } from "../lib/proposalSummary";
import { configStore } from "../stores/config";
import { layoutStore } from "../stores/layout";
import { tabLabel } from "../stores/selectors";
import { runtimeStore } from "../stores/tabRuntime";
import { tabsStore } from "../stores/tabs";
import { terminalPeekStore } from "../stores/terminalPeek";
import { endsManualTurn, turnEndsStore } from "../stores/turnEnds";
import { workspacesStore } from "../stores/workspaces";
import { closeTab } from "./actions/tabs";
import { focusTerminal } from "./actions/view";
import { startupMonitor } from "./startupMonitor";
import { onAgentEventUsage } from "./usage";

/**
 * Eventi dei coding agent: stato del tab, suono e notifica di sistema.
 * `test` è il self-test delle Impostazioni: solo
 * il suono, sempre. Gli eventi il cui tab non esiste (più) sono ignorati.
 */
export function onAgentEvent(ev: AgentEvent): void {
  if (ev.event === "test") {
    playDing();
    return;
  }
  const tab = ev.tab_id ? tabsStore.get(ev.tab_id) : undefined;
  if (!tab) return;
  runtimeStore.agentEvent(tab.key, ev);
  startupMonitor.agentSpoke(tab.key);
  // Un'altra domanda dello stesso dialogo lascia aperto il riquadro in cui si sta rispondendo.
  if (!awaitsTerminalAnswer(runtimeStore.get(tab.key)?.agent)) terminalPeekStore.settled(tab.key);
  if (endsManualTurn(ev.event, tab.automated)) turnEndsStore.record(tab.workspaceId, Date.now());
  onAgentEventUsage(tab.key, ev.event, ev.transcript_path, ev.agent);
  const sound = soundForEvent(ev.event);
  if (sound === "attention") playAttention();
  else if (sound === "ding") playDing();
  // I worker dei task notificano solo via `task-notify` (attenzione, fallito).
  if (shouldSystemNotify(ev.event) && !tab.automated) {
    const ws = workspacesStore.get(tab.workspaceId);
    const label = tabLabel(tab, runtimeStore.get(tab.key), ws, configStore.getState().builtinLaunches);
    const summary =
      ev.event === "finished"
        ? proposalSummary(
            tab.key,
            boardsStore.getState().boards[tab.workspaceId],
            ws?.project_enabled ? projectsStore.getState().views[tab.workspaceId] : undefined,
          ).label
        : "";
    const body = notificationBody(ev.event, label, ev.message);
    void notifyIfUnfocused(tab.key, ws?.name ?? "", summary ? body + "\n" + summary : body);
  }
}

/**
 * Click su una notifica di sistema: la finestra è già in primo piano
 * (backend); qui si seleziona workspace e pannello. Solo stato del layout:
 * i TerminalView non si smontano né cambiano genitore. Tab chiuso: niente.
 */
export function onNotificationActivated(e: { tab_id: string }): void {
  focusTerminal(e.tab_id);
}

/** Il backend chiede di aprire il tab di un worker. */
export function onAutomationSpawn(ev: AutomationSpawn): void {
  // Workspace sconosciuto (rimosso nel frattempo) o tab già aperto: ignora.
  const ws = workspacesStore.get(ev.workspace_id);
  if (!ws || tabsStore.get(ev.tab_id)) return;
  runtimeStore.seed(ev.tab_id, {
    automation: { title: ev.title, status: "starting", agentId: ev.agent_id, cwd: ev.cwd },
  });
  // Apertura sincrona: un secondo evento identico non riapre il tab.
  tabsStore.open(
    {
      key: ev.tab_id,
      workspaceId: ws.id,
      command: "",
      startCommand: ev.command,
      automated: true,
      cwd: ev.cwd,
    },
    configStore.getState().botSettings.names,
  );
  // In secondo piano: non toglie all'utente la vista in cui sta lavorando.
  layoutStore.apply((l) => openTabBackground(l, ws.id, ev.tab_id));
}

export function onAutomationClose(ev: AutomationClose): void {
  closeTab(ev.tab_id);
}

/** Una risposta o un messaggio da Telegram vale come un invio dall'app: l'agente riprende a lavorare. */
export function onUserReplied(ev: { tab_id: string }): void {
  const tab = tabsStore.get(ev.tab_id);
  if (!tab) return;
  if (tab.awaitingFirstMessage) tabsStore.updateTab(ev.tab_id, { awaitingFirstMessage: false });
  runtimeStore.userInput(ev.tab_id, true);
}

export function onAutomationUpdate(ev: AutomationTabInfo): void {
  runtimeStore.automationUpdate(ev.tab_id, ev);
}

/** Riallinea i metadati dei tab automatici già aperti (es. dopo un ricaricamento). */
export async function realignAutomationSessions(): Promise<void> {
  try {
    for (const info of await api.automationSessions()) runtimeStore.automationUpdate(info.tab_id, info);
  } catch (e) {
    report("allineamento dei tab automatici", e);
  }
}
