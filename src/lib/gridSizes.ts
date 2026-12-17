import type { Rect } from "./layout.ts";

// Percentages by row, independent column widths within each row.
export interface GridSizes {
  heights: number[];
  widths: number[][];
}
export type Divider = { row: number; column?: number };

function equal(n: number) {
  return Array<number>(n).fill(100 / n);
}
export function initialSizes(n: number): GridSizes {
  const cols = Math.ceil(Math.sqrt(n)),
    rows = n ? Math.ceil(n / cols) : 0;
  return { heights: equal(rows), widths: Array.from({ length: rows }, (_, i) => equal(Math.min(cols, n - i * cols))) };
}
function valid(a: unknown, n: number): a is number[] {
  return (
    Array.isArray(a) &&
    a.length === n &&
    a.every((x) => Number.isFinite(x) && x > 0) &&
    Math.abs(a.reduce((s, x) => s + x, 0) - 100) < 0.00001
  );
}
export function readSizes(raw: string | null, n: number): GridSizes | undefined {
  if (!raw) return;
  try {
    const v = JSON.parse(raw),
      base = initialSizes(n);
    if (
      valid(v?.heights, base.heights.length) &&
      Array.isArray(v.widths) &&
      v.widths.length === base.widths.length &&
      base.widths.every((w, i) => valid(v.widths[i], w.length))
    )
      return v;
  } catch {
    /* Prefer the automatic grid for invalid preferences. */
  }
}
export function moveDivider(s: GridSizes, { row, column }: Divider, delta: number, min: number): GridSizes {
  const vertical = column !== undefined;
  const a = [...(vertical ? s.widths[row] : s.heights)],
    i = column ?? row;
  const total = a[i] + a[i + 1],
    limit = Math.min(min, total / 2);
  a[i] = Math.max(limit, Math.min(total - limit, a[i] + delta));
  a[i + 1] = total - a[i];
  if (!vertical) return { ...s, heights: a };
  const widths = s.widths.slice();
  widths[row] = a;
  return { ...s, widths };
}
export function sizedRects(s: GridSizes): Rect[] {
  let top = 0;
  return s.widths.flatMap((row, i) => {
    let left = 0;
    const height = s.heights[i];
    const rects = row.map((width) => {
      const rect = { top, left, width, height };
      left += width;
      return rect;
    });
    top += height;
    return rects;
  });
}
