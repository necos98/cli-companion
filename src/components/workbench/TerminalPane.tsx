import { memo, useCallback, useMemo, useState } from "react";
import { useStore } from "../../hooks/useStore";
import { useTerminalBranch } from "../../hooks/useTerminalBranch";
import { useDashboardShown, useShownPane } from "../../hooks/useDashboard";
import { useOverlayShown } from "../../hooks/useView";
import {
  activatePane,
  paneDragEnd,
  paneDragLeave,
  paneDragOver,
  paneDragStart,
  paneDrop,
  switchPaneView,
  toggleMaximizePane,
} from "../../app/actions/panes";
import { onLaunched } from "../../app/startupMonitor";
import { closeTab, handleExit, handleInput, handleStatus, handleTitle } from "../../app/actions/tabs";
import { registerFlush } from "../../app/lifecycle";
import { resolveInputOverride, tabAgentId } from "../../lib/agents";
import { awaitsTerminalAnswer, chatAvailable } from "../../lib/chat";
import { automationTooltip, isIntakeLaunch } from "../../lib/automation";
import { usageText, usageTooltip } from "../../lib/usage";
import { configStore } from "../../stores/config";
import { dashboardPaneView, dashboardStore } from "../../stores/dashboard";
import { paneDragStore } from "../../stores/paneDrag";
import { paneViewOf, paneViewStore } from "../../stores/paneView";
import { launchNameOf } from "../../stores/selectors";
import { sessionTitle } from "../../lib/chatSession";
import { panelWidthPercent, showChanges, showFile } from "../../lib/reviewPanel";
import type { ReviewPanelState } from "../../lib/reviewPanel";
import { runtimeStore, sameStatus, statusOf } from "../../stores/tabRuntime";
import { findTab, tabsStore } from "../../stores/tabs";
import { usageStore } from "../../stores/usage";
import { workspaceById, workspacesStore } from "../../stores/workspaces";
import TerminalView from "../TerminalView";
import { useChatInView } from "../chat/useChatInView";
import { useChatSummary } from "../chat/useChatSummary";
import ReviewPanel from "../review/ReviewPanel";

interface Props {
  tabId: string;
}

/** Quando ogni tab e' comparso in questa esecuzione dell'app: il tempo trascorso dell'intestazione. */
const startedAt = new Map<string, number>();

function sessionStart(tabId: string): number {
  let at = startedAt.get(tabId);
  if (at === undefined) {
    at = Date.now();
    startedAt.set(tabId, at);
  }
  return at;
}

/**
 * Un pannello della griglia: legge dagli archivi solo ciò che mostra (la sua
 * voce dei tab, il suo stato volatile, il suo layout, il suo workspace, il suo
 * utilizzo) e passa a `TerminalView` valori e callback stabili. Un titolo, uno
 * stato o un layout cambiati ridisegnano solo il pannello interessato.
 */
function TerminalPane({ tabId }: Props) {
  const tab = useStore(tabsStore, (s) => findTab(s, tabId));
  const rt = useStore(runtimeStore, (s) => s[tabId]);
  const pane = useShownPane(tabId);
  const inDashboard = useDashboardShown();
  const workspace = useStore(workspacesStore, (s) => (tab ? workspaceById(s, tab.workspaceId) : undefined));
  const dropTarget = useStore(paneDragStore, (s) => s.over === tabId);
  const overlayShown = useOverlayShown();
  const sessionUsage = useStore(usageStore, (s) => s.sessions[tabId]);
  const showUsage = useStore(configStore, (s) => s.showUsage);
  const bots = useStore(configStore, (s) => s.botSettings.agents);
  const builtins = useStore(configStore, (s) => s.builtinLaunches);
  const profiles = useStore(configStore, (s) => s.agentProfiles);
  const workspaceView = useStore(paneViewStore, (s) => paneViewOf(s, tabId));
  const dashboardView = useStore(dashboardStore, (s) => dashboardPaneView(s, tabId));
  const branch = useTerminalBranch(tabId, tab?.workspaceId ?? "");

  const agent = rt?.agent;
  const automation = rt?.automation;
  const ended = agent?.ended === true;

  const summary = useChatSummary(tabId);
  // Pannello destro (Modifiche e File): `null` = chiuso.
  const [panel, setPanel] = useState<ReviewPanelState | null>(null);
  const hasChanges = summary.files.length > 0;
  const openChanges = useCallback(() => setPanel((prev) => showChanges(prev, hasChanges)), [hasChanges]);
  const openFile = useCallback((path: string) => setPanel((prev) => showFile(prev, path)), []);
  const togglePanel = useCallback(
    () => setPanel((prev) => (prev === null ? showChanges(null, hasChanges) : null)),
    [hasChanges],
  );
  const closePanel = useCallback(() => setPanel(null), []);
  const changePanel = useCallback(
    (update: (prev: ReviewPanelState) => ReviewPanelState) => setPanel((prev) => (prev === null ? prev : update(prev))),
    [],
  );

  const status = useStore(runtimeStore, (s) => statusOf(s[tabId]), sameStatus);
  const automationInfo = useMemo(
    () => (automation ? { status: automation.status, tooltip: automationTooltip(automation) } : undefined),
    [automation],
  );
  const usage = useMemo(
    () =>
      showUsage && sessionUsage && !ended
        ? { text: usageText(sessionUsage), title: usageTooltip(sessionUsage) }
        : undefined,
    [showUsage, sessionUsage, ended],
  );

  const agentId = tab?.pendingLaunch
    ? (tab.agentId ?? null)
    : tabAgentId({ agent, startCommand: tab?.startCommand }, profiles);
  // Senza la capability (o senza agente riconosciuto) la vista e' sempre il terminale.
  const chatAgentId = chatAvailable(profiles, agentId) ? agentId : null;
  const chosenView = inDashboard ? dashboardView : workspaceView;
  const paneView = chatAgentId === null ? "terminal" : chosenView;
  // Una bozza non ha ancora un agente che chieda permessi: la chat la annuncia il suo avvio.
  useChatInView(tabId, chatAgentId === null || tab?.pendingLaunch ? null : paneView === "chat");
  const agentName = profiles.find((p) => p.agent_id === agentId)?.agent_name ?? null;
  const changes = chatAgentId !== null ? summary.files.length : 0;
  const panelOpen = panel !== null;
  const sessionMeta = useMemo(
    () => ({ agentName, startedAt: sessionStart(tabId), changes, panelOpen, onTogglePanel: togglePanel }),
    [agentName, tabId, changes, panelOpen, togglePanel],
  );
  const working = agent?.phase === "running" && agent.ended !== true;
  const chatInfo = useMemo(
    () => ({
      agentName: agentName ?? "l'agente",
      workspaceName: workspace?.name ?? "questo progetto",
      workspaceId: tab?.workspaceId ?? null,
      working,
      workerTitle: automation?.title ?? null,
      workerPermission: automation ? (workspace?.worker_permission ?? null) : null,
      onShowChanges: openChanges,
      onOpenFile: openFile,
    }),
    [
      agentName,
      workspace?.name,
      tab?.workspaceId,
      working,
      automation,
      workspace?.worker_permission,
      openChanges,
      openFile,
    ],
  );

  // Titolo automatico: task del worker, primo messaggio della chat, avvio + titolo del terminale.
  const label = sessionTitle({
    workerTitle: automation?.title,
    chatTitle: chatAgentId !== null ? summary.title : null,
    launchName: tab && launchNameOf(tab, workspace, builtins),
    terminalTitle: rt?.title,
    workspaceName: workspace?.name,
  });
  const projectId = workspace?.id;
  const projectName = workspace?.name;
  const project = useMemo(
    () =>
      inDashboard && projectId !== undefined && projectName !== undefined
        ? { id: projectId, name: projectName }
        : undefined,
    [inDashboard, projectId, projectName],
  );
  const cwd = tab?.cwd ?? null;
  const files = summary.files;
  const sidePanel = useMemo(
    () =>
      panel !== null && workspace ? (
        <ReviewPanel
          workspace={workspace}
          cwd={cwd}
          title={label}
          branch={branch}
          files={files}
          state={panel}
          onChange={changePanel}
          onClose={closePanel}
        />
      ) : null,
    [panel, workspace, cwd, label, branch, files, changePanel, closePanel],
  );

  // Tab chiuso nel frattempo: la griglia lo toglie al prossimo render.
  if (!tab) return null;

  const imagePasteSeq = workspace ? resolveInputOverride(profiles, agentId, workspace.kind, "image-paste") : null;
  const awaitingAnswer = awaitsTerminalAnswer(agent);

  return (
    <>
      <TerminalView
        tabId={tabId}
        workspaceId={tab.workspaceId}
        initialCommand={tab.startCommand}
        pendingLaunch={tab.pendingLaunch}
        starting={tab.starting}
        imagePasteSeq={imagePasteSeq}
        restore={tab.restored}
        rect={pane?.rect ?? null}
        active={pane?.visible ?? false}
        focused={(pane?.focused ?? false) && !overlayShown}
        label={label}
        labelPrefix={
          !tab.pendingLaunch && !isIntakeLaunch(tab.launchId, bots)
            ? bots.find((b) => "bot:" + b.id === tab.launchId)?.name
            : undefined
        }
        project={project}
        status={status}
        cwd={tab.cwd}
        intake={isIntakeLaunch(tab.launchId, bots)}
        usage={usage}
        branch={branch}
        chatAgentId={chatAgentId}
        awaitingAnswer={awaitingAnswer}
        paneView={paneView}
        onPaneViewChange={switchPaneView}
        automation={automationInfo}
        maximized={pane?.maximized ?? false}
        dropTarget={dropTarget}
        onActivate={activatePane}
        onClose={closeTab}
        onToggleMaximize={toggleMaximizePane}
        onPaneDragStart={paneDragStart}
        onPaneDragOver={paneDragOver}
        onPaneDragLeave={paneDragLeave}
        onPaneDrop={paneDrop}
        onPaneDragEnd={paneDragEnd}
        registerFlush={registerFlush}
        onExit={handleExit}
        onTitle={handleTitle}
        onStatus={handleStatus}
        onLaunched={onLaunched}
        onInput={handleInput}
        sessionMeta={sessionMeta}
        chatInfo={chatAgentId !== null ? chatInfo : undefined}
        sidePanel={sidePanel}
        sidePanelWidth={panelWidthPercent(panel?.wide ?? false)}
      />
    </>
  );
}

export default memo(TerminalPane);
