// Pagine delle Impostazioni: due ambiti (App e Workspace), ognuno con le sue pagine.
// File a zero dipendenze: importabile sia dall'app sia dai test `node --test`.

export type SettingsScope = "app" | "workspace";

export const APP_TABS = [
  "general",
  "agents",
  "roles",
  "hours",
  "workspaces",
  "telegram",
  "transfer",
  "updates",
] as const;
export const WORKSPACE_TABS = ["w-general", "w-sessions", "w-automation", "w-delivery", "w-repository"] as const;

export type AppTab = (typeof APP_TABS)[number];
export type WorkspaceTab = (typeof WORKSPACE_TABS)[number];
/** Chiave di una pagina delle Impostazioni (le usano `openSettings` e lo store). */
export type SettingsTab = AppTab | WorkspaceTab;

export interface PageInfo {
  id: SettingsTab;
  label: string;
  /** Una riga sotto il titolo della pagina. */
  description: string;
}

const APP_PAGES: readonly PageInfo[] = [
  { id: "general", label: "Generale", description: "Le modifiche si salvano da sole." },
  {
    id: "agents",
    label: "Agenti",
    description: "I coding agent che cli-companion avvia, e dove sono installati.",
  },
  {
    id: "roles",
    label: "Ruoli",
    description: "Un ruolo è un agente con un compito: lo avvii come sessione o lo usano i worker.",
  },
  {
    id: "hours",
    label: "Orari",
    description:
      "Quando le code possono avviare nuovi task e se i workspace hanno una coda ciascuno o una sola. Le fasce valgono per tutti i workspace, ognuno può ignorarle.",
  },
  {
    id: "workspaces",
    label: "Workspace",
    description: "Come nascono i workspace nuovi, e tutti quelli che hai, anche archiviati.",
  },
  {
    id: "telegram",
    label: "Telegram",
    description: "Ricevi gli avvisi, rispondi e gestisci le code dal telefono, con un bot tutto tuo.",
  },
  {
    id: "transfer",
    label: "Backup e trasferimento",
    description: "Salva la configurazione in un file e ritrovala su un altro PC.",
  },
  { id: "updates", label: "Aggiornamenti", description: "Versione dell'app e plugin degli agenti." },
];

const WORKSPACE_PAGES: readonly PageInfo[] = [
  { id: "w-general", label: "Generale", description: "Dove si trova il workspace e con quale shell." },
  {
    id: "w-sessions",
    label: "Sessioni",
    description: "Cosa parte con “Nuova sessione” e cosa trovi nel menu accanto.",
  },
  {
    id: "w-automation",
    label: "Automazione",
    description: "Come i worker lavorano ai task di questo workspace.",
  },
  { id: "w-delivery", label: "Consegna", description: "Cosa fa un worker quando il task è finito." },
  {
    id: "w-repository",
    label: "Repository",
    description: "Preparazione dei worktree e test E2E, per ogni repository trovato.",
  },
];

/** Pagina di partenza di Impostazioni. */
export const DEFAULT_SETTINGS_TAB: SettingsTab = "general";
/** Prima pagina dell'ambito Workspace. */
export const FIRST_WORKSPACE_TAB: SettingsTab = "w-general";

export function isSettingsTab(value: unknown): value is SettingsTab {
  return (
    typeof value === "string" &&
    ((APP_TABS as readonly string[]).includes(value) || (WORKSPACE_TABS as readonly string[]).includes(value))
  );
}

/** Pagina valida: un valore sconosciuto ripiega sulla prima pagina. */
export function normalizeTab(value: unknown): SettingsTab {
  return isSettingsTab(value) ? value : DEFAULT_SETTINGS_TAB;
}

export function scopeOf(tab: SettingsTab): SettingsScope {
  return (WORKSPACE_TABS as readonly string[]).includes(tab) ? "workspace" : "app";
}

export function pagesOf(scope: SettingsScope): readonly PageInfo[] {
  return scope === "workspace" ? WORKSPACE_PAGES : APP_PAGES;
}

export function pageInfo(tab: SettingsTab): PageInfo {
  const found = pagesOf(scopeOf(tab)).find((p) => p.id === tab);
  return found ?? APP_PAGES[0];
}

/** Pagina da mostrare passando a un altro ambito: resta dov'è se è già quello. */
export function tabForScope(current: SettingsTab, scope: SettingsScope): SettingsTab {
  if (scopeOf(current) === scope) return current;
  return scope === "workspace" ? FIRST_WORKSPACE_TAB : DEFAULT_SETTINGS_TAB;
}

/**
 * Il workspace di cui mostrare le impostazioni: quello richiesto se esiste, altrimenti il primo.
 * `null` se non ce n'è nessuno.
 */
export function resolveWorkspaceId(requested: string | undefined, ids: readonly string[]): string | null {
  if (requested !== undefined && ids.includes(requested)) return requested;
  return ids[0] ?? null;
}

/** Titolo della pagina: nell'ambito Workspace segue il nome del workspace. */
export function pageTitle(tab: SettingsTab, workspaceName?: string): { title: string; suffix: string | null } {
  const { label } = pageInfo(tab);
  return { title: label, suffix: scopeOf(tab) === "workspace" && workspaceName ? workspaceName : null };
}
