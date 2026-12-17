// Identità dei tab: cambia solo quando se ne apre, chiude o ripristina uno.
// Lo stato volatile (titolo, agente, busy) sta in `tabRuntime.ts`, così un
// titolo OSC non ridisegna nulla che dipenda solo dall'elenco dei tab.

import { createStore } from "../lib/store.ts";
import { pickBotName } from "../lib/bots.ts";
import type { SessionTab } from "../lib/session.ts";

export interface TabEntry {
  /** Id del tab = `CLI_COMPANION_SESSION`. */
  key: string;
  workspaceId: string;
  /** Avvio da cui è stato aperto il tab (assente = shell semplice). */
  launchId?: string;
  /** Agente dell'avvio integrato da cui è nato il tab (assente = shell o avvio personalizzato). */
  agentId?: string;
  originalAgentId?: string;
  /** Comando dell'avvio ("" = nessuno): è quello che si salva nella sessione. */
  command: string;
  /**
   * Comando iniettato all'apertura del terminale: uguale a `command`, tranne
   * nei tab ripristinati (ripresa della conversazione dell'agente).
   */
  startCommand: string;
  /** Nome del bot della sessione: assegnato sempre, mostrato solo con la funzione attiva. */
  bot: string;
  /** Tab ripristinato da una sessione precedente (mostra la cronologia salvata). */
  restored?: boolean;
  /** Worker di un task: mai salvato né ripristinato, niente scrollback. */
  automated?: boolean;
  /** Cartella di lavoro del worker. */
  cwd?: string;
  /** Quando l'utente l'ha aperto (ms, dal chiamante): assente per i ripristinati e i worker. */
  openedAt?: number;
  /** A new chat waits for its first message before creating a terminal. */
  pendingLaunch?: boolean;
  /** The terminal is opening and has yet to receive the launch command. */
  starting?: boolean;
  /** Launch command was sent, but the first message has not been delivered. */
  awaitingFirstMessage?: boolean;
  launchSettings?: SessionTab["launchSettings"];
}

/** Nell'ordine di creazione, che è l'ordine di render dei `TerminalView` (mai riordinato). */
export type TabsState = readonly TabEntry[];

export function findTab(s: TabsState, key: string): TabEntry | undefined {
  return s.find((t) => t.key === key);
}

/** Accoda un tab. Chiave già presente: stesso stato. */
export function addTab(s: TabsState, tab: TabEntry): TabsState {
  return findTab(s, tab.key) ? s : [...s, tab];
}

/** Toglie un tab. Chiave assente: stesso stato. */
export function removeTab(s: TabsState, key: string): TabsState {
  return findTab(s, key) ? s.filter((t) => t.key !== key) : s;
}

/** Accoda solo i tab con chiave nuova, senza riordinare né toccare quelli presenti. */
export function mergeTabs(s: TabsState, incoming: readonly TabEntry[]): TabsState {
  const known = new Set(s.map((t) => t.key));
  const fresh = incoming.filter((t) => {
    if (known.has(t.key)) return false;
    known.add(t.key);
    return true;
  });
  return fresh.length === 0 ? s : [...s, ...fresh];
}

/** Nome per un nuovo bot: unico rispetto ai bot dei tab presenti. */
export function nextBotName(s: TabsState, pool: readonly string[], random?: () => number): string {
  return pickBotName(
    pool,
    s.map((t) => t.bot),
    random,
  );
}

/**
 * Archivio dei tab. `open` è sincrono: due tab aperti di seguito vedono già
 * il precedente e non prendono lo stesso nome (prima serviva un ref aggiornato a mano).
 */
export function createTabsStore(random?: () => number) {
  const store = createStore<TabsState>([]);
  return {
    ...store,
    /** Apre un tab con nome bot unico rispetto ai tab presenti; `null` se la chiave esiste già. */
    open(tab: Omit<TabEntry, "bot">, pool: readonly string[]): TabEntry | null {
      const current = store.getState();
      if (findTab(current, tab.key)) return null;
      const entry: TabEntry = { ...tab, bot: nextBotName(current, pool, random) };
      store.set(addTab(current, entry));
      return entry;
    },
    remove: (key: string) => store.update((s) => removeTab(s, key)),
    merge: (incoming: readonly TabEntry[]) => store.update((s) => mergeTabs(s, incoming)),
    get: (key: string) => findTab(store.getState(), key),
    updateTab: (
      key: string,
      patch: Partial<
        Pick<
          TabEntry,
          | "agentId"
          | "originalAgentId"
          | "launchId"
          | "command"
          | "startCommand"
          | "pendingLaunch"
          | "starting"
          | "awaitingFirstMessage"
          | "launchSettings"
        >
      >,
    ) => store.update((s) => (findTab(s, key) ? s.map((t) => (t.key === key ? { ...t, ...patch } : t)) : s)),
  };
}

export const tabsStore = createTabsStore();
