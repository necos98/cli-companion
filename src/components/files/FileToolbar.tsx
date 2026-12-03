import { Eye, EyeOff, RefreshCw } from "lucide-react";
import PanelHeaderButton from "../tasks/PanelHeaderButton";
import { Input } from "../ui/input";

interface FileToolbarProps {
  query: string;
  onQueryChange: (query: string) => void;
  showIgnored: boolean;
  onShowIgnoredChange: (show: boolean) => void;
  onRefresh: () => void;
}

/** Barra dell'albero: filtro sui nomi gia' caricati, "Mostra file ignorati" e "Aggiorna". */
export default function FileToolbar({
  query,
  onQueryChange,
  showIgnored,
  onShowIgnoredChange,
  onRefresh,
}: FileToolbarProps) {
  return (
    <div className="flex flex-shrink-0 items-center gap-1 border-b px-2 py-1.5">
      <Input
        type="search"
        aria-label="Filtra i file caricati"
        placeholder="Filtra i file caricati"
        value={query}
        onChange={(e) => onQueryChange(e.target.value)}
        className="h-7 min-w-0 flex-1 px-2 text-[11px]"
      />
      <PanelHeaderButton
        icon={showIgnored ? Eye : EyeOff}
        label="Mostra file ignorati"
        title="Mostra i file ignorati da git (attenuati)"
        pressed={showIgnored}
        onClick={() => onShowIgnoredChange(!showIgnored)}
      />
      <PanelHeaderButton
        icon={RefreshCw}
        label="Aggiorna"
        title="Rileggi le cartelle aperte, lo stato git e il file"
        onClick={onRefresh}
      />
    </div>
  );
}
