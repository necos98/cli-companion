import type { ReactNode } from "react";
import { FolderPlus, X } from "lucide-react";
import type { SearchFolders } from "../../bindings/SearchFolders";
import { pickSearchFolder } from "../../app/actions/projectDiscovery";
import { Button } from "../ui/button";

interface Props {
  folders: SearchFolders;
  onAdd: (path: string) => void;
  onRemove: (path: string) => void;
  /** La finestra di scelta non si è aperta. */
  onError: (error: unknown) => void;
  /** Esito della ricerca, accanto alla sua cartella. */
  status?: (path: string) => ReactNode;
}

/**
 * Le cartelle in cui si cercano i progetti nuovi, con aggiunta e rimozione: in "Nuovo workspace" e nelle
 * Impostazioni. Quella automatica non si toglie: basta aggiungerne una per passare a un elenco proprio.
 */
export default function SearchFolderList({ folders, onAdd, onRemove, onError, status }: Props) {
  const add = async () => {
    try {
      const path = await pickSearchFolder();
      if (path !== null) onAdd(path);
    } catch (e) {
      onError(e);
    }
  };

  return (
    <div className="flex flex-col items-start gap-1.5">
      {folders.folders.length > 0 && (
        <ul aria-label="Cartelle controllate" className="flex w-full flex-col gap-1">
          {folders.folders.map((path) => (
            <li key={path} className="flex min-h-7 items-center gap-2 text-[12px]">
              <span className="min-w-0 truncate font-mono" title={path}>
                {path}
              </span>
              <span className="min-w-0 flex-1 text-muted-foreground">{status?.(path)}</span>
              {folders.automatic ? (
                <span className="flex-none text-[11px] text-muted-foreground">automatica</span>
              ) : (
                <Button
                  size="icon"
                  variant="ghost"
                  className="h-7 w-7 flex-none"
                  aria-label={`Non cercare più in ${path}`}
                  title="Non cercare più qui"
                  onClick={() => onRemove(path)}
                >
                  <X />
                </Button>
              )}
            </li>
          ))}
        </ul>
      )}
      <Button size="sm" variant="outline" onClick={() => void add()}>
        <FolderPlus />
        {folders.folders.length > 0 ? "Aggiungi cartella" : "Scegli cartella"}
      </Button>
    </div>
  );
}
