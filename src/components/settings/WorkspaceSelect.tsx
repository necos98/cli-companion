import { useMemo } from "react";
import { useStore } from "../../hooks/useStore";
import { settingsWorkspaces } from "../../lib/settingsWorkspaces";
import type { Workspace } from "../../lib/tauri";
import { cn } from "../../lib/utils";
import { workspacesStore } from "../../stores/workspaces";
import { rowSelectClass } from "./shared";

const workspaceOption = (ws: Workspace) => (
  <option key={ws.id} value={ws.id}>
    {ws.name}
  </option>
);

/** La tendina che sceglie il workspace da configurare: in ordine alfabetico, con gli archiviati in coda. */
export default function WorkspaceSelect({ value, onChange }: { value: string | null; onChange: (id: string) => void }) {
  const list = useStore(workspacesStore, (s) => s.list);
  const { active, archived } = useMemo(() => settingsWorkspaces(list), [list]);

  return (
    <select
      value={value ?? ""}
      disabled={list.length === 0}
      onChange={(e) => onChange(e.target.value)}
      aria-label="Workspace"
      className={cn(rowSelectClass, "mb-2 w-full")}
    >
      {list.length === 0 && <option value="">Nessun workspace</option>}
      {active.map((block) =>
        block.kind === "workspace" ? (
          workspaceOption(block.ws)
        ) : (
          <optgroup key={`group:${block.key}`} label={block.name}>
            {block.shown.map(workspaceOption)}
          </optgroup>
        ),
      )}
      {archived.length > 0 && <optgroup label="Archiviati">{archived.map(workspaceOption)}</optgroup>}
    </select>
  );
}
