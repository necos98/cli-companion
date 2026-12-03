import { useId, useMemo } from "react";
import type { KeyboardEvent } from "react";
import { folderDot, stateOf } from "../../lib/fileGit";
import type { GitIndex } from "../../lib/fileGit";
import { isDir, isEntryRow } from "../../lib/fileTree";
import type { EntryRow, TreeRow } from "../../lib/fileTree";
import { treeKeyAction } from "../../lib/fileTreeNav";
import type { TreeKeyAction } from "../../lib/fileTreeNav";
import { useWindowedList } from "../../hooks/useWindowedList";
import { activeDescendantId } from "../../lib/virtualWindow";
import { FileTreeRow, NoticeTreeRow, ROW_HEIGHT } from "./FileTreeRow";

/** Righe disegnate oltre quelle visibili, sopra e sotto. */
const OVERSCAN_ROWS = 8;

interface FileTreeProps {
  /** Le righe visibili (gia' filtrate). */
  rows: readonly TreeRow[];
  /** Riga attiva della tastiera; `null` = la prima. */
  activePath: string | null;
  /** File aperto in anteprima. */
  selectedPath: string | null;
  git: GitIndex;
  /** Clic su una riga: apre il file o alterna la cartella. */
  onPick: (row: EntryRow) => void;
  onKeyAction: (action: TreeKeyAction) => void;
}

/**
 * Albero virtualizzato (righe di altezza fissa: ne esistono solo quelle visibili piu' poche di
 * margine). E' un `tree`: prende il fuoco lui e la riga attiva e' indicata con
 * `aria-activedescendant` (solo se la riga e' disegnata: col fuoco da tastiera la si porta in vista);
 * frecce, Home/Fine, Invio e Spazio sono in `treeKeyAction`. L'anello sul contenitore resta visibile
 * anche quando la riga attiva e' scorsa via.
 */
export default function FileTree({ rows, activePath, selectedPath, git, onPick, onKeyAction }: FileTreeProps) {
  const treeId = useId();
  const { scrollerRef, range, onScroll, reveal, pageSize, revealOnKeyboardFocus } = useWindowedList(
    rows.length,
    ROW_HEIGHT,
    OVERSCAN_ROWS,
  );

  const activeIndex = useMemo(() => {
    const index = rows.findIndex((r) => isEntryRow(r) && r.path === activePath);
    return index >= 0 ? index : rows.findIndex(isEntryRow);
  }, [rows, activePath]);

  const onKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    const action = treeKeyAction(rows, activePath, e.key, pageSize());
    if (action === null) return;
    e.preventDefault();
    if (action.type === "move") reveal(rows.findIndex((r) => isEntryRow(r) && r.path === action.path));
    onKeyAction(action);
  };

  const visible = rows.slice(range.start, range.end).map((row, offset) => {
    if (!isEntryRow(row)) return <NoticeTreeRow key={row.key} row={row} />;
    const index = range.start + offset;
    const gitState = stateOf(git, row.path);
    return (
      <FileTreeRow
        key={row.path}
        row={row}
        domId={`${treeId}-${index}`}
        selected={row.path === selectedPath}
        active={index === activeIndex}
        gitState={gitState}
        changesBelow={gitState === null && isDir(row.entry) ? folderDot(git, row.path) : null}
        onPick={onPick}
      />
    );
  });

  return (
    <div
      ref={scrollerRef}
      role="tree"
      aria-label="File e cartelle"
      tabIndex={0}
      aria-activedescendant={activeDescendantId(treeId, activeIndex, range)}
      onFocus={(e) => revealOnKeyboardFocus(e, activeIndex)}
      onScroll={onScroll}
      onKeyDown={onKeyDown}
      className="group min-h-0 flex-1 overflow-y-auto focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-inset focus-visible:ring-ring"
    >
      <div
        style={{
          paddingTop: range.start * ROW_HEIGHT,
          paddingBottom: Math.max(0, rows.length - range.end) * ROW_HEIGHT,
        }}
      >
        {visible}
      </div>
    </div>
  );
}
