import { memo } from "react";
import { useStore } from "../../hooks/useStore";
import { useShownView, useViewWorkspaceId } from "../../hooks/useView";
import { navStore } from "../../stores/nav";
import { visibleWorkspaces, workspacesStore } from "../../stores/workspaces";
import InboxView from "../inbox/InboxView";
import Workbench from "../workbench/Workbench";
import CodeSection from "./CodeSection";
import HomeView from "./HomeView";
import TasksSection from "./TasksSection";
import TopLine from "./TopLine";
import WorkspaceHeader from "./WorkspaceHeader";

/**
 * Area principale, a destra della sidebar: in cima la riga del percorso e di "Adesso"; sotto Home, In attesa
 * di te, Terminali o il workspace mostrato (intestazione e sezioni Sessioni · Task · Codice). Le sessioni restano
 * sempre montate: Task e Codice le coprono sotto l'intestazione, Home e In attesa di te coprono tutta l'area sotto
 * la riga in cima, e Terminali le mostra tutte insieme nella stessa area, senza l'intestazione del workspace.
 * Nessun overlay di navigazione oltre a questo.
 */
function MainArea() {
  const view = useShownView();
  const shownId = useViewWorkspaceId();
  const section = useStore(navStore, (s) => s.section);
  const ws = useStore(workspacesStore, (s) => visibleWorkspaces(s).find((w) => w.id === shownId));
  // Un workspace archiviato nel frattempo non si mostra: si torna alla Home.
  const page = view === "workspace" && !ws ? "home" : view;

  return (
    <main className="flex min-w-0 flex-1 flex-col bg-pane-area">
      <TopLine view={page} ws={ws} />
      <div className="relative flex min-h-0 flex-1 flex-col">
        {ws && page !== "terminals" && <WorkspaceHeader ws={ws} />}
        <div className="relative flex min-h-0 flex-1">
          <Workbench />
          {ws && page === "workspace" && section === "tasks" && (
            <div className="absolute inset-0 z-20 flex flex-col bg-pane-area">
              <TasksSection workspace={ws} />
            </div>
          )}
          {ws && page === "workspace" && section === "code" && (
            <div className="absolute inset-0 z-20 flex flex-col bg-pane-area">
              <CodeSection workspace={ws} />
            </div>
          )}
        </div>
        {(page === "home" || page === "inbox") && (
          <div className="absolute inset-0 z-30 overflow-y-auto bg-pane-area">
            {page === "home" ? <HomeView /> : <InboxView />}
          </div>
        )}
      </div>
    </main>
  );
}

export default memo(MainArea);
