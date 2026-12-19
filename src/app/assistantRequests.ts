// Ciò che l'assistente chiede all'interfaccia (`assistant-ui-request`): spostarsi, dire cosa aspetta l'utente, aprire
// una sessione, ripristinare un workspace archiviato. L'esito torna sempre al backend, che lo riferisce: un'azione non
// riuscita non passa per fatta.

import type { AssistantLaunch } from "../bindings/AssistantLaunch";
import type { AssistantLaunchPlan } from "../bindings/AssistantLaunchPlan";
import type { AssistantPlace } from "../bindings/AssistantPlace";
import type { AssistantUiAction } from "../bindings/AssistantUiAction";
import type { AssistantUiReply } from "../bindings/AssistantUiReply";
import type { AssistantUiRequest } from "../bindings/AssistantUiRequest";
import { computeInbox } from "../hooks/useInbox";
import { samePlan, waitingItems } from "../lib/assistant";
import { isBotLaunch } from "../lib/botLaunch";
import { chatAvailable } from "../lib/chat";
import { chatDrafts } from "../lib/chatDrafts";
import { errorMessage, report } from "../lib/errors";
import { botLaunchLabel, launchBlockReason } from "../lib/launchMenu";
import { api } from "../lib/tauri";
import type { BotLaunch, BuiltinLaunch, Launch, Workspace } from "../lib/tauri";
import { workspaceEnvKey } from "../lib/usage";
import { chatSendsStore } from "../stores/chatSends";
import { configStore, defaultLaunchFor } from "../stores/config";
import { tabsStore } from "../stores/tabs";
import { uiStore } from "../stores/ui";
import { visibleWorkspaces, workspacesStore } from "../stores/workspaces";
import { sendChatMessage } from "./actions/chat";
import { closeSettings, openAgentSettings, openSettings, openWorkspaceSettings } from "./actions/settings";
import { intakeLaunchFor, newTabKey, spawnBotFromMenu, spawnTab } from "./actions/tabs";
import { closePalette, focusTerminal, goHome, goInbox, goTerminals, openManager, openWorkspace } from "./actions/view";
import { restoreWorkspace } from "./actions/workspaces";

/** Quanto si aspetta il terminale nuovo, se l'agente prepara prima il suo ambiente. */
const TAB_TIMEOUT_MS = 20_000;
/** Quanto si aspetta che l'agente riceva il primo messaggio: meno di quanto aspetta il backend. */
const FIRST_MESSAGE_TIMEOUT_MS = 60_000;

const done: AssistantUiReply = { kind: "done" };

function workspace(id: string): Workspace {
  const ws = visibleWorkspaces(workspacesStore.getState()).find((w) => w.id === id);
  if (!ws) throw new Error("Il workspace non c'è più.");
  return ws;
}

function go(place: AssistantPlace): void {
  // Impostazioni e palette coprirebbero la pagina.
  closePalette();
  if (place.to !== "settings") closeSettings();
  switch (place.to) {
    case "home":
      return goHome();
    case "waiting":
      return goInbox(place.workspace_id === null ? null : workspace(place.workspace_id).id);
    case "terminals":
      return goTerminals();
    case "workspace":
      return openWorkspace(workspace(place.workspace_id).id, place.section ?? undefined);
    case "session":
      if (!tabsStore.get(place.tab_id)) throw new Error("La sessione è stata chiusa.");
      return focusTerminal(place.tab_id);
    case "task":
      return openManager(workspace(place.workspace_id).id, { taskId: place.task_id });
    case "settings":
      switch (place.page.kind) {
        case "app":
          return openSettings();
        case "agents":
          return openAgentSettings();
        case "roles":
          return uiStore.openSettings("roles");
        case "workspace":
          return openWorkspaceSettings(workspace(place.page.workspace_id));
      }
  }
}

type AnyLaunch = Launch | BuiltinLaunch | BotLaunch;

/** L'avvio che partirebbe adesso; `undefined` = una shell semplice. */
function launchOf(ws: Workspace, which: AssistantLaunch): AnyLaunch | undefined {
  if (which === "default") return defaultLaunchFor(configStore.getState(), ws);
  const intake = intakeLaunchFor(ws);
  if (!intake) throw new Error("Nessun ruolo attivo ha la skill Task Intake: ripristinalo in Impostazioni › Ruoli.");
  return intake;
}

function planOf(ws: Workspace, launch: AnyLaunch | undefined): AssistantLaunchPlan {
  const { agentProfiles, integrations } = configStore.getState();
  const agentId = launch && "agent_id" in launch ? launch.agent_id : null;
  const blocked = launch && isBotLaunch(launch) ? launch.blocked_reason : null;
  const unready = agentId && launchBlockReason({ agent_id: agentId }, integrations, workspaceEnvKey(ws));
  const reason = blocked ?? unready;
  if (reason) throw new Error(reason);
  return {
    launch_id: launch?.id ?? null,
    label: !launch ? "Shell vuota" : isBotLaunch(launch) ? botLaunchLabel(launch) : launch.name,
    takes_message: chatAvailable(agentProfiles, agentId),
  };
}

/** Aspetta che il tab si apra: alcuni avvii preparano prima l'ambiente dell'agente. */
function tabOpened(key: string): Promise<void> {
  return new Promise((resolve, reject) => {
    const finish = (settle: () => void) => {
      clearTimeout(timer);
      unsubscribe();
      settle();
    };
    const check = () => tabsStore.get(key) && finish(resolve);
    const unsubscribe = tabsStore.subscribe(check);
    const timer = setTimeout(() => finish(() => reject(new Error("La sessione non si è aperta."))), TAB_TIMEOUT_MS);
    check();
  });
}

/** Il primo messaggio di una sessione appena aperta. Se non parte resta nel suo campo, da inviare a mano. */
async function sendFirstMessage(key: string, text: string): Promise<void> {
  // Un agente fermo su un dialogo lo trattiene: oltre il limite si rinuncia, così non parte più tardi da solo.
  const timer = setTimeout(() => chatSendsStore.cancel(key), FIRST_MESSAGE_TIMEOUT_MS);
  try {
    if (await sendChatMessage(key, text)) return;
  } finally {
    clearTimeout(timer);
  }
  if (tabsStore.get(key)) chatDrafts.update(key, (draft) => ({ ...draft, text: draft.text || text }));
  throw new Error("La sessione è aperta, ma il messaggio non è partito: lo trovi da inviare nella sua chat.");
}

type OpenAction = Extract<AssistantUiAction, { kind: "open" }>;

async function open({ workspace_id, launch: which, plan, text }: OpenAction): Promise<void> {
  const ws = workspace(workspace_id);
  const launch = launchOf(ws, which);
  if (!samePlan(planOf(ws, launch), plan)) throw new Error("L'avvio del workspace è cambiato: chiedilo di nuovo.");
  const key = newTabKey();
  closePalette();
  closeSettings();
  if (launch && isBotLaunch(launch)) void spawnBotFromMenu(ws, launch, key);
  else spawnTab(ws, launch, key);
  await tabOpened(key);
  if (text !== null) await sendFirstMessage(key, text);
}

async function restore(id: string): Promise<AssistantUiReply> {
  try {
    await restoreWorkspace(id);
    return done;
  } catch (e) {
    // Il dettaglio può nominare file del PC: resta nel log, perché il motivo lo legge anche il modello.
    report("ripristino del workspace", e);
    return { kind: "failed", reason: "Il ripristino non è riuscito: riprova in Impostazioni › App › Workspace." };
  }
}

async function perform(action: AssistantUiAction): Promise<AssistantUiReply> {
  switch (action.kind) {
    case "go":
      go(action.place);
      return done;
    case "list-waiting": {
      const items = computeInbox();
      const workspaces = visibleWorkspaces(workspacesStore.getState());
      return { kind: "waiting", items: waitingItems(items, workspaces), total: items.length };
    }
    case "plan-launch": {
      const ws = workspace(action.workspace_id);
      return { kind: "plan", plan: planOf(ws, launchOf(ws, action.launch)) };
    }
    case "open":
      await open(action);
      return done;
    case "restore-workspace":
      return restore(action.workspace_id);
  }
}

/** Esegue una richiesta del backend e ne riporta l'esito. */
export async function onAssistantUiRequest({ id, action }: AssistantUiRequest): Promise<void> {
  const reply = await perform(action).catch((e): AssistantUiReply => ({ kind: "failed", reason: errorMessage(e) }));
  await api.assistantUiReply(id, reply).catch((e) => report("risposta all'assistente", e));
}
