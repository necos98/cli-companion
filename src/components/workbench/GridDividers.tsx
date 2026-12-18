import { useLayoutEffect, useRef } from "react";
import { useStore } from "../../hooks/useStore";
import { layoutStore, shownLayout } from "../../stores/layout";
import { initialSizes, readSizes, moveDivider, type Divider, type GridSizes } from "../../lib/gridSizes";

function apply(id: string, n: number, sizes?: GridSizes) {
  layoutStore.apply((l) => ({
    ...l,
    groups: l.groups.map((g) => (g.workspaceId === id && g.order.length === n ? { ...g, sizes } : g)),
  }));
}
/** Divisori della griglia del workspace mostrato; `hidden` = la griglia è di un'altra vista, i divisori restano montati. */
export default function GridDividers({ hidden }: { hidden: boolean }) {
  const group = useStore(layoutStore, (s) => {
    const l = shownLayout(s);
    return l.groups.find((g) => g.workspaceId === l.activeWorkspaceId);
  });
  const id = group?.workspaceId,
    n = group?.order.length ?? 0;
  const key = "pane-sizes-v1:" + id + ":" + n;
  const drag = useRef<{ start: number; sizes: GridSizes; current: GridSizes; pointer: number; key: string } | null>(
    null,
  );
  useLayoutEffect(() => {
    if (!id || n < 2) return;
    let raw = null;
    try {
      raw = localStorage.getItem(key);
    } catch {
      /* Storage disabled */
    }
    apply(id, n, readSizes(raw, n));
    return () => {
      drag.current = null;
    };
  }, [id, n, key]);
  if (hidden || !id || !group || group.maximizedTabId || n < 2) return null;
  const sizes = group.sizes?.widths.flat().length === n ? group.sizes : initialSizes(n);
  function save(value?: GridSizes) {
    try {
      if (value) localStorage.setItem(key, JSON.stringify(value));
      else localStorage.removeItem(key);
    } catch {
      /* In-memory layout still works. */
    }
  }
  const handle = (d: Divider, left: number, top: number, span: number) => {
    const vertical = d.column !== undefined;
    const style = vertical
      ? { left: left + "%", top: top + "%", height: span + "%", width: 6, marginLeft: -3, cursor: "col-resize" }
      : { left: 0, top: top + "%", width: "100%", height: 6, marginTop: -3, cursor: "row-resize" };
    const resize = (el: HTMLElement, base: GridSizes, pixels: number) => {
      const parent = el.parentElement!;
      const size = Math.max(1, vertical ? parent.clientWidth : parent.clientHeight);
      const next = moveDivider(base, d, (100 * pixels) / size, (100 * (vertical ? 270 : 170)) / size);
      apply(id, n, next);
      return next;
    };
    return (
      <button
        key={key + ":" + d.row + ":" + d.column}
        type="button"
        aria-label={vertical ? "Ridimensiona colonne" : "Ridimensiona righe"}
        title="Trascina o usa le frecce. Doppio clic per ripristinare la griglia"
        style={style}
        className="absolute z-10 touch-none rounded-full hover:bg-primary/40 focus-visible:bg-primary/50 active:bg-primary/60"
        onDoubleClick={() => {
          apply(id, n);
          save();
        }}
        onKeyDown={(e) => {
          const direction = vertical ? ["ArrowLeft", "ArrowRight"] : ["ArrowUp", "ArrowDown"];
          if (e.key === "Home") {
            apply(id, n);
            save();
            e.preventDefault();
            return;
          }
          if (!direction.includes(e.key)) return;
          e.preventDefault();
          save(resize(e.currentTarget, sizes, direction[0] === e.key ? -16 : 16));
        }}
        onPointerDown={(e) => {
          if (e.button !== 0 || drag.current) return;
          e.preventDefault();
          e.currentTarget.setPointerCapture(e.pointerId);
          drag.current = { start: vertical ? e.clientX : e.clientY, sizes, current: sizes, pointer: e.pointerId, key };
        }}
        onPointerMove={(e) => {
          const a = drag.current;
          if (!a || a.key !== key || a.pointer !== e.pointerId || !e.currentTarget.hasPointerCapture(e.pointerId))
            return;
          a.current = resize(e.currentTarget, a.sizes, (vertical ? e.clientX : e.clientY) - a.start);
        }}
        onLostPointerCapture={(e) => {
          if (drag.current?.pointer === e.pointerId) {
            save(drag.current.current);
            drag.current = null;
          }
        }}
      />
    );
  };
  let top = 0;
  return sizes.widths.flatMap((widths, row) => {
    let left = 0;
    const handles = widths
      .slice(0, -1)
      .map((w, column) => handle({ row, column }, (left += w), top, sizes.heights[row]));
    top += sizes.heights[row];
    if (row < sizes.heights.length - 1) handles.push(handle({ row }, 0, top, 100));
    return handles;
  });
}
