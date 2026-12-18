import { useEffect, useId, useMemo, useState } from "react";
import { RefreshCw } from "lucide-react";
import { addSearchFolder, discoverProjects, removeSearchFolder } from "../../app/actions/projectDiscovery";
import type { NewProject } from "../../bindings/NewProject";
import { useStore } from "../../hooks/useStore";
import { errorMessage } from "../../lib/errors";
import { discoveredProjects, discoveryMessage, isSearching } from "../../lib/newProjects";
import { cn } from "../../lib/utils";
import { filterWorkspaces } from "../../lib/workspaceSearch";
import { projectDiscoveryStore } from "../../stores/projectDiscovery";
import PanelHeaderButton from "../tasks/PanelHeaderButton";
import { Input } from "../ui/input";
import SearchFolderList from "./SearchFolderList";

interface Props {
  /** Cartella scritta nel modulo: il progetto corrispondente risulta scelto. */
  selectedPath: string;
  onPick: (project: NewProject) => void;
  onError: (message: string | null) => void;
}

/**
 * "Nuovo workspace": le cartelle di progetto non ancora collegate, in ordine alfabetico, e quelle in cui si cercano.
 * La ricerca riparte a ogni apertura (il componente si monta con il dialogo) e con "Aggiorna".
 */
export default function NewProjectPicker({ selectedPath, onPick, onError }: Props) {
  const discovery = useStore(projectDiscoveryStore);
  const [query, setQuery] = useState("");
  const headingId = useId();
  const { folders, loadError, scans } = discovery;
  const all = useMemo(() => discoveredProjects(folders, scans), [folders, scans]);
  const shown = useMemo(() => filterWorkspaces(all, query), [all, query]);
  const searching = isSearching(discovery);

  useEffect(() => {
    void discoverProjects();
  }, []);

  const changeFolders = async (change: Promise<void>) => {
    onError(null);
    try {
      await change;
      await discoverProjects();
    } catch (e) {
      onError(errorMessage(e));
    }
  };

  const folderStatus = (path: string) => {
    const scan = scans[path];
    if (!scan) return "ricerca in corso…";
    return scan.error && <span className="text-destructive">{scan.error}</span>;
  };

  return (
    <section aria-labelledby={headingId} className="flex flex-col gap-2">
      <div className="flex items-center justify-between gap-2">
        <h3 id={headingId} className="text-xs font-semibold">
          Progetti non ancora aggiunti
        </h3>
        <PanelHeaderButton
          icon={RefreshCw}
          label="Aggiorna l'elenco dei progetti"
          title="Aggiorna"
          iconClassName={cn(searching && "animate-spin")}
          onClick={() => void discoverProjects()}
        />
      </div>

      {all.length > 0 && (
        <>
          <Input
            type="search"
            aria-label="Filtra i progetti"
            placeholder="Filtra i progetti"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            className="h-8 text-[13px]"
          />
          <div
            role="radiogroup"
            aria-labelledby={headingId}
            className="flex max-h-56 flex-col overflow-y-auto rounded-md border empty:hidden"
          >
            {shown.map((project) => (
              <ProjectOption
                key={project.path}
                project={project}
                group={headingId}
                checked={project.path === selectedPath}
                showPath={(folders?.folders.length ?? 0) > 1}
                onPick={onPick}
              />
            ))}
          </div>
        </>
      )}

      <p role="status" className="text-xs text-muted-foreground">
        {discoveryMessage(discovery, all.length, shown.length)}
      </p>
      {loadError && <p className="text-xs text-destructive">{loadError}</p>}

      {folders && (
        <div>
          {folders.folders.length > 0 && <p className="mb-1 text-xs font-semibold">Cartelle controllate</p>}
          <SearchFolderList
            folders={folders}
            status={folderStatus}
            onAdd={(path) => void changeFolders(addSearchFolder(path))}
            onRemove={(path) => void changeFolders(removeSearchFolder(path))}
            onError={(e) => onError(errorMessage(e))}
          />
        </div>
      )}
    </section>
  );
}

interface OptionProps {
  project: NewProject;
  /** Nome del gruppo di radio: le frecce si muovono al suo interno. */
  group: string;
  checked: boolean;
  /** Con più cartelle di ricerca due progetti possono avere lo stesso nome. */
  showPath: boolean;
  onPick: (project: NewProject) => void;
}

function ProjectOption({ project, group, checked, showPath, onPick }: OptionProps) {
  return (
    <label
      title={project.path}
      className="flex cursor-pointer items-center gap-2.5 border-b px-2.5 py-1.5 text-[13px] last:border-b-0 hover:bg-surface-2 has-checked:bg-surface-2 has-focus-visible:ring-1 has-focus-visible:ring-inset has-focus-visible:ring-ring"
    >
      <input type="radio" name={group} checked={checked} onChange={() => onPick(project)} />
      <span className="min-w-0 flex-1">
        <span className="block truncate font-medium">{project.name}</span>
        {showPath && <span className="block truncate font-mono text-[11px] text-muted-foreground">{project.path}</span>}
        {project.contains_workspace && (
          <span className="block text-[11px] text-muted-foreground">Contiene una cartella già aggiunta</span>
        )}
        {project.error && <span className="block text-[11px] text-destructive">{project.error}</span>}
      </span>
      {!project.error && (
        <span className="flex-none rounded border px-1.5 py-px text-[10px] text-muted-foreground">
          {project.git ? "Git" : "senza Git"}
        </span>
      )}
    </label>
  );
}
