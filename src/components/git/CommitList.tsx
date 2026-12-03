import { useCallback, useId, useLayoutEffect, useMemo, useRef, useState } from "react";
import type { KeyboardEvent } from "react";
import type { AgentBot } from "../../bindings/AgentBot";
import type { GitCommit } from "../../bindings/GitCommit";
import type { Task } from "../../lib/board";
import { graphLaneCount } from "../../lib/gitGraph";
import type { GraphRow } from "../../lib/gitGraph";
import { nearBottom, nextListIndex, scrollTopToReveal, windowRange } from "../../lib/virtualWindow";
import type { WindowRange } from "../../lib/virtualWindow";
import { COMMIT_ROW_HEIGHT } from "./CommitGraph";
import CommitRow from "./CommitRow";

/** Righe disegnate oltre quelle visibili, sopra e sotto. */
const OVERSCAN_ROWS = 6;
/** Distanza dal fondo (in pixel) a cui si chiede la pagina successiva. */
const LOAD_MORE_THRESHOLD_PX = 3 * COMMIT_ROW_HEIGHT;

interface CommitListProps {
  /** Commit da mostrare, dal piu' recente (gia' filtrati dalla ricerca). */
  commits: readonly GitCommit[];
  /** Le righe del grafo dei commit caricati; `null` quando la ricerca nasconde dei commit. */
  graph: readonly GraphRow[] | null;
  selectedHash: string | null;
  /** Task di ogni commit dei branch `task/*`, per hash. */
  taskOf: (hash: string) => Task | undefined;
  bots: readonly AgentBot[];
  now: number;
  hasMore: boolean;
  /** Chiede la pagina successiva: la lista lo fa da sola quando si arriva in fondo. */
  onLoadMore: () => void;
  onSelect: (commit: GitCommit) => void;
  ariaLabel: string;
}

/**
 * Elenco virtualizzato dei commit (righe di altezza fissa: ne esistono solo quelle visibili piu'
 * poche di margine) con selezione e scorrimento infinito. E' un `listbox`: la lista prende il
 * fuoco e la riga attiva e' indicata con `aria-activedescendant` (frecce, Home/End, Pag su/giu',
 * Invio o Spazio aprono il commit).
 */
export default function CommitList({
  commits,
  graph,
  selectedHash,
  taskOf,
  bots,
  now,
  hasMore,
  onLoadMore,
  onSelect,
  ariaLabel,
}: CommitListProps) {
  const listId = useId();
  const scrollerRef = useRef<HTMLDivElement>(null);
  const [range, setRange] = useState<WindowRange>({ start: 0, end: 0 });
  // La riga attiva e' un commit, non una posizione: ricerca e aggiornamento cambiano le posizioni.
  const [activeHash, setActiveHash] = useState<string | null>(null);
  const count = commits.length;
  const activeIndex = useMemo(
    () =>
      Math.max(
        0,
        commits.findIndex((c) => c.hash === activeHash),
      ),
    [commits, activeHash],
  );
  const graphLanes = useMemo(() => (graph ? graphLaneCount(graph) : 1), [graph]);

  const syncWindow = useCallback(() => {
    const scroller = scrollerRef.current;
    if (!scroller) return;
    const { scrollTop, clientHeight } = scroller;
    const next = windowRange({
      scrollTop,
      viewportHeight: clientHeight,
      rowHeight: COMMIT_ROW_HEIGHT,
      count,
      overscan: OVERSCAN_ROWS,
    });
    // Lo stato cambia solo se cambia la finestra: scorrere dentro la stessa riga non ridisegna nulla.
    setRange((prev) => (prev.start === next.start && prev.end === next.end ? prev : next));
    if (hasMore && nearBottom(scrollTop, clientHeight, count * COMMIT_ROW_HEIGHT, LOAD_MORE_THRESHOLD_PX)) {
      onLoadMore();
    }
  }, [count, hasMore, onLoadMore]);

  // La finestra segue anche il ridimensionamento del pannello e l'arrivo di nuovi commit.
  useLayoutEffect(() => {
    syncWindow();
    const scroller = scrollerRef.current;
    if (!scroller || typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(syncWindow);
    observer.observe(scroller);
    return () => observer.disconnect();
  }, [syncWindow]);

  const pick = useCallback(
    (index: number) => {
      const commit = commits[index];
      if (!commit) return;
      setActiveHash(commit.hash);
      onSelect(commit);
    },
    [commits, onSelect],
  );

  const onKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    const scroller = scrollerRef.current;
    if (!scroller) return;
    if (e.key === "Enter" || e.key === " ") {
      e.preventDefault();
      pick(activeIndex);
      return;
    }
    const page = Math.floor(scroller.clientHeight / COMMIT_ROW_HEIGHT);
    const next = nextListIndex(count, activeIndex, e.key, page);
    if (next === null) return;
    e.preventDefault();
    setActiveHash(commits[next].hash);
    scroller.scrollTop = scrollTopToReveal(next, scroller.scrollTop, scroller.clientHeight, COMMIT_ROW_HEIGHT);
  };

  const rows = [];
  for (let index = range.start; index < Math.min(range.end, count); index++) {
    const commit = commits[index];
    rows.push(
      <CommitRow
        key={commit.hash}
        commit={commit}
        index={index}
        total={count}
        domId={`${listId}-${index}`}
        graph={graph?.[index] ?? null}
        graphLanes={graphLanes}
        selected={commit.hash === selectedHash}
        active={index === activeIndex}
        task={taskOf(commit.hash)}
        bots={bots}
        now={now}
        onPick={pick}
      />,
    );
  }

  return (
    <div
      ref={scrollerRef}
      role="listbox"
      aria-label={ariaLabel}
      tabIndex={0}
      aria-activedescendant={count > 0 ? `${listId}-${activeIndex}` : undefined}
      onScroll={syncWindow}
      onKeyDown={onKeyDown}
      className="min-h-0 flex-1 overflow-y-auto focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-inset focus-visible:ring-ring"
    >
      <div className="relative" style={{ height: count * COMMIT_ROW_HEIGHT }}>
        {rows}
      </div>
    </div>
  );
}
