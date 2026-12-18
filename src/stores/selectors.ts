// Derivazioni pure condivise dai componenti: etichette, stati aggregati e
// sessioni della sidebar e della Home. Prendono lo stato degli archivi come
// argomenti, così si testano senza React.

import { countNeedingInput } from "../lib/agents.ts";
import type { TabStatus } from "../lib/agents.ts";
import { sessionDot } from "../lib/chatSession.ts";
import type { LayoutState } from "../lib/layout.ts";
import { allLaunches } from "../lib/launch.ts";
import type { StatusTone } from "../lib/status.ts";
import type { BuiltinLaunch, Workspace } from "../lib/tauri.ts";
import { sameStatus, statusOf } from "./tabRuntime.ts";
import type { RuntimeState, TabRuntime } from "./tabRuntime.ts";
import type { TabEntry, TabsState } from "./tabs.ts";

/** Sessione aperta di un workspace, come mostrata nella sidebar e nella Home. */
export interface SidebarTerminal {
  key: string;
  workspaceId: string;
  label: string;
  status: TabStatus;
  /**
   * Lo stato mostrato (pallino e parola): quello del tab e, per un worker, quello del suo task. Da usare
   * al posto di `status` per sapere se la sessione lavora, aspetta l'utente o è finita.
   */
  tone: StatusTone;
  /** Sessione di un worker (task della coda): nella sidebar segue quelle dell'utente, con il badge AUTO. */
  worker: boolean;
  /** Quando è stata aperta (ms); assente per quelle ripristinate. */
  openedAt?: number;
  /** È il pannello attivo del gruppo mostrato. */
  active: boolean;
}

/** Il nome dell'avvio da cui è nato il tab, se esiste ancora. */
export function launchNameOf(
  tab: Pick<TabEntry, "launchId">,
  ws: Workspace | undefined,
  builtins: BuiltinLaunch[],
): string | undefined {
  return tab.launchId && ws ? allLaunches(ws, builtins).find((l) => l.id === tab.launchId)?.name : undefined;
}

/**
 * Etichetta di un tab: titolo del task (worker) > titolo OSC > nome
 * dell'avvio > nome del workspace. Il worker mostra il titolo del task perché
 * il titolo OSC dell'agente cambia di continuo. Il nome interno della sessione
 * (`TabEntry.bot`) non si mostra mai.
 */
export function tabLabel(
  tab: TabEntry,
  rt: TabRuntime | undefined,
  ws: Workspace | undefined,
  builtins: BuiltinLaunch[],
): string {
  if (rt?.automation?.title) return rt.automation.title;
  return rt?.title ?? launchNameOf(tab, ws, builtins) ?? ws?.name ?? "";
}

/** Sessioni di un workspace, nell'ordine della griglia (worker compresi, segnati). */
export function sidebarTerminals(
  workspaceId: string,
  layout: LayoutState,
  tabs: TabsState,
  runtime: RuntimeState,
  workspaces: readonly Workspace[],
  builtins: BuiltinLaunch[],
): SidebarTerminal[] {
  const group = layout.groups.find((g) => g.workspaceId === workspaceId);
  if (!group) return [];
  const tabByKey = new Map(tabs.map((t) => [t.key, t]));
  return group.order.flatMap((key) => {
    const tab = tabByKey.get(key);
    return tab ? [terminalOf(tab, group.activeTabId === key, runtime, workspaces, builtins)] : [];
  });
}

/** Prima le sessioni dell'utente, poi quelle dei worker, ciascun gruppo nell'ordine della griglia. */
export function manualFirst(sessions: readonly SidebarTerminal[]): SidebarTerminal[] {
  return [...sessions.filter((t) => !t.worker), ...sessions.filter((t) => t.worker)];
}

/** Sessioni aperte di tutti i workspace (Home, palette), workspace per workspace nell'ordine dell'elenco. */
export function allSessions(
  layout: LayoutState,
  tabs: TabsState,
  runtime: RuntimeState,
  workspaces: readonly Workspace[],
  builtins: BuiltinLaunch[],
): SidebarTerminal[] {
  return workspaces.flatMap((w) => sidebarTerminals(w.id, layout, tabs, runtime, workspaces, builtins));
}

function terminalOf(
  tab: TabEntry,
  active: boolean,
  runtime: RuntimeState,
  workspaces: readonly Workspace[],
  builtins: BuiltinLaunch[],
): SidebarTerminal {
  const rt = runtime[tab.key];
  const ws = workspaces.find((w) => w.id === tab.workspaceId);
  const status = statusOf(rt);
  const terminal: SidebarTerminal = {
    key: tab.key,
    workspaceId: tab.workspaceId,
    label: tabLabel(tab, rt, ws, builtins),
    status,
    tone: sessionDot(status.tone, rt?.automation?.status),
    worker: tab.automated === true,
    active,
  };
  if (tab.openedAt !== undefined) terminal.openedAt = tab.openedAt;
  return terminal;
}

/** Stesse sessioni? (per non ridisegnare la riga se non cambia nulla di visibile) */
export function sameSidebarTerminals(a: SidebarTerminal[], b: SidebarTerminal[]): boolean {
  return (
    a.length === b.length &&
    a.every((t, i) => {
      const u = b[i];
      return (
        t.key === u.key &&
        t.workspaceId === u.workspaceId &&
        t.label === u.label &&
        t.tone === u.tone &&
        t.worker === u.worker &&
        t.openedAt === u.openedAt &&
        t.active === u.active &&
        sameStatus(t.status, u.status)
      );
    })
  );
}

/** Quanti terminali aspettano una risposta (❗). */
export function attentionCount(tabs: TabsState, runtime: RuntimeState): number {
  return countNeedingInput(tabs.map((t) => statusOf(runtime[t.key])));
}
