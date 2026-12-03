import { memo } from "react";
import { clampLane } from "../../lib/gitGraph";
import type { GraphRow } from "../../lib/gitGraph";

/** Altezza di una riga della lista: il grafo la riempie, cosi' le linee si uniscono da una riga all'altra. */
export const COMMIT_ROW_HEIGHT = 40;

const LANE_WIDTH = 12;
const GRAPH_PADDING = 8;
const NODE_RADIUS = 4;
const MERGE_HOLE_RADIUS = 1.6;
const STROKE_WIDTH = 2;
const NODE_Y = COMMIT_ROW_HEIGHT / 2;
const CURVE_Y = (NODE_Y + COMMIT_ROW_HEIGHT) / 2;

/** Una tinta per corsia, dalle variabili del tema (come i colori di stato del resto dell'app). */
const LANE_COLORS = [
  "var(--primary)",
  "var(--status-running)",
  "var(--status-attention)",
  "var(--status-finished)",
  "var(--destructive)",
] as const;

const laneX = (lane: number): number => GRAPH_PADDING + clampLane(lane) * LANE_WIDTH;
const laneColor = (lane: number): string => LANE_COLORS[clampLane(lane) % LANE_COLORS.length];

/** Larghezza in pixel di un grafo con `lanes` corsie. */
export const graphWidth = (lanes: number): number => GRAPH_PADDING * 2 + (lanes - 1) * LANE_WIDTH;

interface CommitGraphProps {
  row: GraphRow;
  /** Corsie del grafo intero: tutte le righe hanno la stessa larghezza. */
  lanes: number;
  /** Il commit e' un merge (piu' genitori): il suo nodo e' vuoto al centro. */
  merge: boolean;
}

function Segment({ x1, y1, x2, y2, color }: { x1: number; y1: number; x2: number; y2: number; color: string }) {
  return <line x1={x1} y1={y1} x2={x2} y2={y2} style={{ stroke: color }} strokeWidth={STROKE_WIDTH} />;
}

/** Disegno di una riga del grafo: linee che passano, linea dall'alto, linee verso i genitori e nodo. */
function CommitGraph({ row, lanes, merge }: CommitGraphProps) {
  const x = laneX(row.lane);
  return (
    <svg
      width={graphWidth(lanes)}
      height={COMMIT_ROW_HEIGHT}
      aria-hidden="true"
      focusable="false"
      className="flex-shrink-0"
    >
      {row.passing.map((lane) => (
        <Segment
          key={`p${lane}`}
          x1={laneX(lane)}
          y1={0}
          x2={laneX(lane)}
          y2={COMMIT_ROW_HEIGHT}
          color={laneColor(lane)}
        />
      ))}
      {row.lineAbove && <Segment x1={x} y1={0} x2={x} y2={NODE_Y} color={laneColor(row.lane)} />}
      {row.outgoing.map((lane, index) =>
        clampLane(lane) === clampLane(row.lane) ? (
          <Segment key={`o${index}`} x1={x} y1={NODE_Y} x2={x} y2={COMMIT_ROW_HEIGHT} color={laneColor(lane)} />
        ) : (
          <path
            key={`o${index}`}
            d={`M ${x} ${NODE_Y} C ${x} ${CURVE_Y} ${laneX(lane)} ${CURVE_Y} ${laneX(lane)} ${COMMIT_ROW_HEIGHT}`}
            fill="none"
            style={{ stroke: laneColor(lane) }}
            strokeWidth={STROKE_WIDTH}
          />
        ),
      )}
      <circle cx={x} cy={NODE_Y} r={NODE_RADIUS} style={{ fill: laneColor(row.lane) }} />
      {merge && <circle cx={x} cy={NODE_Y} r={MERGE_HOLE_RADIUS} className="fill-base" />}
    </svg>
  );
}

export default memo(CommitGraph);
