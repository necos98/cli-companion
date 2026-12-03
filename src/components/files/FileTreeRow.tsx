import { ChevronDown, ChevronRight, File, Folder, FolderOpen } from "lucide-react";
import type { FilesGitState } from "../../bindings/FilesGitState";
import { isDir } from "../../lib/fileTree";
import type { EntryRow, NoticeKind, NoticeRow } from "../../lib/fileTree";
import { cn } from "@/lib/utils";
import FileGitBadge, { FolderChangeDot } from "./FileGitBadge";

/** Altezza fissa di ogni riga: serve alla virtualizzazione. */
export const ROW_HEIGHT = 24;
/** Rientro per livello di profondita'. */
const INDENT_PX = 12;
/** Margine sinistro di una riga della radice. */
const BASE_PADDING_PX = 6;

const NOTICE_TEXT: Record<NoticeKind, string> = {
  loading: "Caricamento…",
  error: "Impossibile leggere la cartella: richiudila e riaprila per riprovare.",
  empty: "Cartella vuota",
  truncated: "Elenco troncato: ci sono altri elementi non mostrati.",
};

const rowPadding = (depth: number): number => BASE_PADDING_PX + depth * INDENT_PX;

interface FileTreeRowProps {
  row: EntryRow;
  domId: string;
  /** E' il file aperto in anteprima. */
  selected: boolean;
  /** E' la riga attiva della tastiera. */
  active: boolean;
  /** Stato git dell'elemento (badge). */
  gitState: FilesGitState | null;
  /** Per una cartella senza stato proprio: lo stato piu' grave di cio' che contiene (punto). */
  changesBelow: FilesGitState | null;
  onPick: (row: EntryRow) => void;
}

/** Una riga dell'albero: cartella (con freccia) o file, con il badge git; gli elementi ignorati sono attenuati. */
export function FileTreeRow({ row, domId, selected, active, gitState, changesBelow, onPick }: FileTreeRowProps) {
  const dir = isDir(row.entry);
  const Chevron = row.expanded ? ChevronDown : ChevronRight;
  const FolderIcon = row.expanded ? FolderOpen : Folder;
  return (
    <div
      id={domId}
      role="treeitem"
      aria-level={row.depth + 1}
      aria-expanded={dir ? row.expanded : undefined}
      aria-selected={selected}
      title={row.path}
      onClick={() => onPick(row)}
      style={{ height: ROW_HEIGHT, paddingLeft: rowPadding(row.depth) }}
      className={cn(
        "flex cursor-pointer items-center gap-1 pr-2 text-xs text-foreground hover:bg-surface-2",
        selected && "bg-surface-2 font-medium",
        active && "group-focus-visible:ring-1 group-focus-visible:ring-inset group-focus-visible:ring-ring",
        row.entry.ignored && "opacity-50",
      )}
    >
      {dir ? (
        <>
          <Chevron className="h-3 w-3 flex-shrink-0" aria-hidden="true" />
          <FolderIcon className="h-3.5 w-3.5 flex-shrink-0 text-primary" aria-hidden="true" />
        </>
      ) : (
        <File className="ml-4 h-3.5 w-3.5 flex-shrink-0 text-muted-foreground" aria-hidden="true" />
      )}
      <span className="min-w-0 flex-1 truncate font-mono">{row.entry.name}</span>
      {gitState ? <FileGitBadge state={gitState} /> : changesBelow && <FolderChangeDot state={changesBelow} />}
    </div>
  );
}

/** Riga di servizio sotto una cartella aperta (caricamento, errore, vuota, troncata). */
export function NoticeTreeRow({ row }: { row: NoticeRow }) {
  return (
    <div
      role="none"
      style={{ height: ROW_HEIGHT, paddingLeft: rowPadding(row.depth) + INDENT_PX }}
      className={cn(
        "flex items-center pr-2 text-[11px] italic",
        row.notice === "error" ? "text-destructive" : "text-muted-foreground",
      )}
    >
      <span className="truncate">{NOTICE_TEXT[row.notice]}</span>
    </div>
  );
}
