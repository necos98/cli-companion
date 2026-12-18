import { openAddWorkspace } from "../../app/actions/settings";
import { useStore } from "../../hooks/useStore";
import { useViewWorkspaceId } from "../../hooks/useView";
import { visibleWorkspaces, workspacesStore } from "../../stores/workspaces";
import Logo from "../Logo";
import NewSessionButton from "../shell/NewSessionButton";
import { Button } from "../ui/button";

/** Dashboard senza terminali: invita ad avviare una sessione nell'ultimo workspace mostrato (o nel primo). */
export default function DashboardEmpty() {
  const shownId = useViewWorkspaceId();
  const ws = useStore(workspacesStore, (s) => {
    const visible = visibleWorkspaces(s);
    return visible.find((w) => w.id === shownId) ?? visible[0];
  });
  return (
    <div className="absolute inset-[3px] flex flex-col items-center justify-center gap-3 rounded-[10px] border bg-pane-area p-5">
      <Logo size={40} />
      <span className="text-[13px] font-medium">Nessun terminale attivo</span>
      <span className="max-w-[420px] text-center text-xs text-muted-foreground">
        {ws
          ? `Qui compaiono i terminali di tutti i workspace. Avvia un agente o una shell in ${ws.name}, o scegli un altro workspace dalla sidebar.`
          : "Qui compaiono i terminali di tutti i workspace. Aggiungine uno per avviare la prima sessione."}
      </span>
      {ws ? (
        <NewSessionButton ws={ws} />
      ) : (
        <Button size="sm" onClick={openAddWorkspace}>
          Aggiungi workspace
        </Button>
      )}
    </div>
  );
}
