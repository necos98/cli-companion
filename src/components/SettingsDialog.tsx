import { useEffect, useMemo } from "react";
import { Dialog, DialogContent, DialogDescription, DialogTitle } from "./ui/dialog";
import GeneralPage from "./settings/GeneralPage";
import IntegrationsPage from "./settings/IntegrationsPage";
import RolesPage from "./settings/RolesPage";
import HoursPage from "./settings/HoursPage";
import WorkspacesPage from "./settings/WorkspacesPage";
import TelegramPage from "./settings/TelegramPage";
import UpdatesPage from "./settings/UpdatesPage";
import WorkspaceGeneralPage from "./settings/WorkspaceGeneralPage";
import SessionsPage from "./settings/SessionsPage";
import AutomationPage from "./settings/AutomationPage";
import DeliveryPage from "./settings/DeliveryPage";
import RepoPage from "./settings/RepoPage";
import SaveStatus from "./settings/SaveStatus";
import { rowSelectClass } from "./settings/shared";
import { closeSettings } from "../app/actions/settings";
import { resetSaveStatus } from "../app/actions/settingsSave";
import { useStore } from "../hooks/useStore";
import { pageInfo, pagesOf, pageTitle, resolveWorkspaceId, scopeOf, tabForScope } from "../lib/settingsPages";
import type { SettingsScope, SettingsTab } from "../lib/settingsPages";
import type { Workspace } from "../lib/tauri";
import { cn } from "../lib/utils";
import { layoutStore, viewWorkspaceId } from "../stores/layout";
import { uiStore } from "../stores/ui";
import { workspacesStore } from "../stores/workspaces";

const SCOPES: readonly { id: SettingsScope; label: string }[] = [
  { id: "app", label: "App" },
  { id: "workspace", label: "Workspace" },
];

/** La pagina di un ambito App: non dipende da nessun workspace. */
function renderAppPage(tab: SettingsTab) {
  switch (tab) {
    case "agents":
      return <IntegrationsPage />;
    case "roles":
      return <RolesPage />;
    case "hours":
      return <HoursPage />;
    case "workspaces":
      return <WorkspacesPage />;
    case "telegram":
      return <TelegramPage />;
    case "updates":
      return <UpdatesPage />;
    default:
      return <GeneralPage />;
  }
}

/** La pagina di un ambito Workspace, riferita al workspace scelto. */
function renderWorkspacePage(tab: SettingsTab, workspace: Workspace) {
  switch (tab) {
    case "w-sessions":
      return <SessionsPage workspace={workspace} />;
    case "w-automation":
      return <AutomationPage workspace={workspace} />;
    case "w-delivery":
      return <DeliveryPage workspace={workspace} />;
    case "w-repository":
      return <RepoPage workspace={workspace} />;
    default:
      return <WorkspaceGeneralPage workspace={workspace} />;
  }
}

/**
 * Impostazioni: un dialogo con l'interruttore App · Workspace e le pagine dell'ambito scelto. Apertura, pagina e
 * workspace stanno nello store ui (così ogni punto dell'app può aprire una pagina precisa); ogni modifica si salva
 * da sola e la conferma “Salvato” è una sola, in cima alla pagina.
 */
export default function SettingsDialog() {
  const { open: isOpen, tab: requestedTab, workspaceId: requestedWorkspaceId } = useStore(uiStore, (s) => s.settings);
  // C'è un aggiornamento disponibile (pallino sulla voce del menu).
  const updateAvailable = useStore(uiStore, (s) => s.updateAvailable);
  const list = useStore(workspacesStore, (s) => s.list);
  // Il workspace che si sta guardando: quello proposto passando all'ambito Workspace senza una richiesta precisa.
  const viewed = useStore(layoutStore, viewWorkspaceId);

  const tab = requestedTab;
  const scope = scopeOf(tab);
  const ids = useMemo(() => list.map((w) => w.id), [list]);
  const workspaceId = resolveWorkspaceId(requestedWorkspaceId ?? viewed ?? undefined, ids);
  const workspace = list.find((w) => w.id === workspaceId);
  const active = useMemo(() => list.filter((w) => !w.archived), [list]);
  const archived = useMemo(() => list.filter((w) => w.archived), [list]);

  // Ogni apertura riparte senza la conferma dell'ultimo salvataggio.
  useEffect(() => {
    if (isOpen) resetSaveStatus();
  }, [isOpen]);

  const goTo = (next: SettingsTab, nextWorkspaceId: string | null = workspaceId) =>
    uiStore.openSettings(next, nextWorkspaceId ?? undefined);

  const { title, suffix } = pageTitle(tab, workspace?.name);
  const { description } = pageInfo(tab);

  return (
    <Dialog
      open={isOpen}
      onOpenChange={(o) => {
        if (o) return;
        // I campi di testo salvano all'uscita dal campo e chiudere il dialogo non genera un blur: l'elemento con
        // il focus esce prima, così la bozza in corso parte a salvare invece di andare persa.
        if (document.activeElement instanceof HTMLElement) document.activeElement.blur();
        closeSettings();
      }}
    >
      <DialogContent
        className="gap-0 p-0"
        onCloseAutoFocus={(e) => {
          // Nessun trigger a cui tornare: il focus va al terminale attivo.
          e.preventDefault();
          document.querySelector<HTMLElement>('[data-focused="true"] .xterm-helper-textarea')?.focus();
          // Rete di sicurezza: se nessun layer Radix e' aperto ma il body e'
          // rimasto con pointer-events bloccato, lo ripristina.
          if (
            document.body.style.pointerEvents === "none" &&
            !document.querySelector("[data-radix-popper-content-wrapper], [role='dialog'], [role='menu']")
          ) {
            document.body.style.pointerEvents = "";
          }
        }}
      >
        <div className="flex min-h-0 flex-1">
          <nav
            aria-label="Pagine delle impostazioni"
            className="flex w-[220px] flex-shrink-0 flex-col gap-0.5 overflow-y-auto border-r p-3"
          >
            <div role="group" aria-label="Ambito" className="mb-2 flex rounded-md border border-border-strong p-0.5">
              {SCOPES.map((s) => (
                <button
                  key={s.id}
                  type="button"
                  aria-pressed={scope === s.id}
                  onClick={() => goTo(tabForScope(tab, s.id))}
                  className={cn(
                    "flex-1 rounded px-2 py-1 text-[12px] transition-colors focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring",
                    scope === s.id
                      ? "bg-accent font-medium text-foreground"
                      : "text-muted-foreground hover:text-foreground",
                  )}
                >
                  {s.label}
                </button>
              ))}
            </div>

            {scope === "workspace" && (
              <select
                value={workspace?.id ?? ""}
                disabled={list.length === 0}
                onChange={(e) => goTo(tab, e.target.value)}
                aria-label="Workspace"
                className={cn(rowSelectClass, "mb-2 w-full")}
              >
                {list.length === 0 && <option value="">Nessun workspace</option>}
                {active.map((w) => (
                  <option key={w.id} value={w.id}>
                    {w.name}
                  </option>
                ))}
                {archived.length > 0 && (
                  <optgroup label="Archiviati">
                    {archived.map((w) => (
                      <option key={w.id} value={w.id}>
                        {w.name}
                      </option>
                    ))}
                  </optgroup>
                )}
              </select>
            )}

            {pagesOf(scope).map((page) => (
              <button
                key={page.id}
                type="button"
                disabled={scope === "workspace" && !workspace}
                onClick={() => goTo(page.id)}
                aria-current={tab === page.id ? "page" : undefined}
                className={cn(
                  "flex w-full items-center gap-2 rounded-md px-2 py-1.5 text-left text-[13px] transition-colors disabled:cursor-not-allowed disabled:opacity-40",
                  tab === page.id
                    ? "bg-accent font-medium text-foreground"
                    : "text-muted-foreground hover:bg-accent/50 hover:text-foreground",
                )}
              >
                {page.label}
                {page.id === "updates" && updateAvailable && (
                  <span
                    className="h-1.5 w-1.5 rounded-full bg-primary"
                    title="Aggiornamento disponibile"
                    role="img"
                    aria-label="Aggiornamento disponibile"
                  />
                )}
              </button>
            ))}
            {scope === "workspace" && !workspace && (
              <p className="px-2 pt-1 text-[11px] text-muted-foreground">Aggiungi un workspace per configurarlo.</p>
            )}
          </nav>

          <section className="flex min-w-0 flex-1 flex-col">
            <header className="flex flex-wrap items-start gap-x-4 gap-y-1 border-b py-4 pl-6 pr-14">
              <div className="min-w-0 flex-1 basis-72">
                <DialogTitle className="text-[17px] tracking-[-0.01em]">
                  {title}
                  {suffix && <span className="font-normal text-muted-foreground"> · {suffix}</span>}
                </DialogTitle>
                <DialogDescription className="mt-1 max-w-[60ch] text-[13px]">{description}</DialogDescription>
              </div>
              <SaveStatus />
            </header>
            <div className="min-h-0 flex-1 overflow-y-auto px-6 pb-7 pt-1.5">
              {scope === "app" ? (
                renderAppPage(tab)
              ) : workspace ? (
                // Un workspace diverso riparte da una pagina nuova: bozze e stati locali non si trascinano.
                <div key={workspace.id}>{renderWorkspacePage(tab, workspace)}</div>
              ) : (
                <p className="py-3.5 text-[13px] text-muted-foreground">
                  Nessun workspace. Aggiungi una cartella per configurarlo.
                </p>
              )}
            </div>
          </section>
        </div>
      </DialogContent>
    </Dialog>
  );
}
