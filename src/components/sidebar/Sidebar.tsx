import { memo, useEffect, useMemo } from "react";
import { Plus } from "lucide-react";
import { openAddWorkspace } from "../../app/actions/settings";
import { openWorkspace } from "../../app/actions/view";
import { useStore } from "../../hooks/useStore";
import { useViewWorkspaceId } from "../../hooks/useView";
import { useActivitySignals } from "../../hooks/useWorkspaceActivity";
import { useWorkspaceSearch } from "../../hooks/useWorkspaceSearch";
import { groupKeys, listedIn } from "../../lib/workspaceGroups";
import { navStore } from "../../stores/nav";
import { uiStore } from "../../stores/ui";
import { visibleWorkspaces, workspacesStore } from "../../stores/workspaces";
import { usePanelNow } from "../tasks/usePanelNow";
import WorkspaceSearchBar from "../WorkspaceSearchBar";
import GroupSection from "./GroupSection";
import GroupsToggle from "./GroupsToggle";
import ListEnd from "./ListEnd";
import WorkspaceRow from "./WorkspaceRow";
import { sidebarStore } from "./sidebarState";
import { ICON_BTN } from "./styles";

/**
 * Albero dei workspace con intestazione, ricerca, filtri e avvisi: gruppo → workspace → sessioni. Le righe leggono da
 * sole i propri dati: qui cambia solo l'elenco (aggiunta, rimozione, ordine, gruppi, ricerca, filtri).
 */
function Sidebar() {
  const workspaces = useStore(workspacesStore, visibleWorkspaces);
  // Un solo orologio per l'attività dei workspace e i tempi delle sessioni di tutte le righe.
  const now = usePanelNow(true);
  const signals = useActivitySignals();
  const { query, setQuery, filters, setFilters, knownUsers, blocks, narrowed, emptyMessage } = useWorkspaceSearch(
    workspaces,
    signals,
    now,
  );
  const allGroups = useMemo(() => groupKeys(workspaces), [workspaces]);
  const shownId = useViewWorkspaceId();
  // Errore dell'ultima operazione, oppure avviso dell'app (es. avvio rifiutato).
  const error = useStore(sidebarStore, (s) => s.error);
  const notice = useStore(uiStore, (s) => s.notice);

  // Il workspace mostrato è sempre aperto nell'albero (gli altri restano come li ha lasciati l'utente).
  useEffect(() => {
    if (shownId) navStore.expand(shownId);
  }, [shownId]);

  // Via dall'albero (e dal filtro di "In attesa di te") i workspace rimossi o archiviati e i gruppi rimasti senza.
  useEffect(() => {
    navStore.retainWorkspaces(new Set(workspaces.map((w) => w.id)));
    navStore.retainGroups(allGroups);
  }, [workspaces, allGroups]);

  const [first] = listedIn(blocks);

  return (
    <div className="flex min-h-0 flex-1 flex-col overflow-hidden">
      <div className="flex items-center justify-between pb-1.5 pl-[17px] pr-3 pt-4 text-[11px] font-medium uppercase tracking-[0.07em] text-faint">
        <span>Workspace</span>
        <span className="flex items-center gap-0.5">
          <GroupsToggle keys={allGroups} forceOpen={narrowed} />
          <button
            type="button"
            onClick={openAddWorkspace}
            title="Aggiungi workspace"
            aria-label="Aggiungi workspace"
            className={ICON_BTN}
          >
            <Plus />
          </button>
        </span>
      </div>

      {workspaces.length > 0 && (
        <WorkspaceSearchBar
          query={query}
          onQueryChange={setQuery}
          filters={filters}
          onFiltersChange={setFilters}
          knownUsers={knownUsers}
          onSubmit={() => first && openWorkspace(first.id)}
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
        {workspaces.length > 0 && blocks.length === 0 && (
          <p className="mt-2 px-2 text-[13px] text-muted-foreground">{emptyMessage}</p>
        )}
        {blocks.map((block) =>
          block.kind === "group" ? (
            <GroupSection key={block.key} group={block} signals={signals} now={now} forceOpen={narrowed} />
          ) : (
            <WorkspaceRow key={block.ws.id} ws={block.ws} now={now} />
          ),
        )}
        {blocks.length > 0 && <ListEnd />}
      </div>
    </div>
  );
}

export default memo(Sidebar);
