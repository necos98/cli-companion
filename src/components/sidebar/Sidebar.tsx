import { memo, useEffect } from "react";
import { Plus } from "lucide-react";
import { openAddWorkspace } from "../../app/actions/settings";
import { openWorkspace } from "../../app/actions/view";
import { useStore } from "../../hooks/useStore";
import { useViewWorkspaceId } from "../../hooks/useView";
import { useActivitySignals } from "../../hooks/useWorkspaceActivity";
import { useWorkspaceSearch } from "../../hooks/useWorkspaceSearch";
import { noShownWorkspace } from "../../lib/workspaceFilters";
import { navStore } from "../../stores/nav";
import { uiStore } from "../../stores/ui";
import { visibleWorkspaces, workspacesStore } from "../../stores/workspaces";
import { usePanelNow } from "../tasks/usePanelNow";
import WorkspaceSearchBar from "../WorkspaceSearchBar";
import WorkspaceRow from "./WorkspaceRow";
import { sidebarStore } from "./sidebarState";
import { ICON_BTN } from "./styles";

/**
 * Albero dei workspace con intestazione, ricerca, filtri e avvisi: workspace → sessioni. Le righe leggono da
 * sole i propri dati: qui cambia solo l'elenco (aggiunta, rimozione, ordine, ricerca, filtri).
 */
function Sidebar() {
  const workspaces = useStore(workspacesStore, visibleWorkspaces);
  // Un solo orologio per l'attività dei workspace e i tempi delle sessioni di tutte le righe.
  const now = usePanelNow(true);
  const signals = useActivitySignals();
  const { query, setQuery, filters, setFilters, shown } = useWorkspaceSearch(workspaces, signals, now);
  const shownId = useViewWorkspaceId();
  // Errore dell'ultima operazione, oppure avviso dell'app (es. avvio rifiutato).
  const error = useStore(sidebarStore, (s) => s.error);
  const notice = useStore(uiStore, (s) => s.notice);

  // Il workspace mostrato è sempre aperto nell'albero (gli altri restano come li ha lasciati l'utente).
  useEffect(() => {
    if (shownId) navStore.expand(shownId);
  }, [shownId]);

  // Via dall'albero (e dal filtro di "In attesa di te") i workspace rimossi o archiviati.
  useEffect(() => {
    navStore.retainWorkspaces(new Set(workspaces.map((w) => w.id)));
  }, [workspaces]);

  return (
    <div className="flex min-h-0 flex-1 flex-col overflow-hidden">
      <div className="flex items-center justify-between pb-1.5 pl-[17px] pr-3 pt-4 text-[11px] font-medium uppercase tracking-[0.07em] text-faint">
        <span>Workspace</span>
        <button
          type="button"
          onClick={openAddWorkspace}
          title="Aggiungi workspace"
          aria-label="Aggiungi workspace"
          className={ICON_BTN}
        >
          <Plus />
        </button>
      </div>

      {workspaces.length > 0 && (
        <WorkspaceSearchBar
          query={query}
          onQueryChange={setQuery}
          filters={filters}
          onFiltersChange={setFilters}
          onSubmit={() => shown[0] && openWorkspace(shown[0].id)}
          className="mx-2 mb-1.5"
        />
      )}

      {(error ?? notice) && <p className="px-4 pb-2 text-xs text-destructive">{error ?? notice}</p>}

      <div className="flex flex-1 flex-col gap-px overflow-y-auto px-2 pb-2">
        {workspaces.length === 0 && (
          <p className="mt-2 px-2 text-[13px] text-muted-foreground">
            Nessun workspace. Aggiungi una cartella per iniziare.
          </p>
        )}
        {workspaces.length > 0 && shown.length === 0 && (
          <p className="mt-2 px-2 text-[13px] text-muted-foreground">{noShownWorkspace(query, filters)}</p>
        )}
        {shown.map((ws) => (
          <WorkspaceRow key={ws.id} ws={ws} now={now} />
        ))}
      </div>
    </div>
  );
}

export default memo(Sidebar);
