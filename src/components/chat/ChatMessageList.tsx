import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import type { ReactNode } from "react";
import type { ChatProposal, ChatTimelineBlock } from "../../lib/chatProposals";
import { VIRTUALIZE_FROM, blockHeights, isAtBottom, variableWindow } from "../../lib/chatVirtual";
import type { ChatFeatures } from "../../lib/tauri";
import ChatItemRow from "./ChatItemRow";

/** Pixel disegnati in piu' sopra e sotto la parte visibile. */
const OVERSCAN_PX = 900;

interface Props {
  tabId: string;
  blocks: ChatTimelineBlock[];
  features: ChatFeatures | null;
  /** In fondo alla lista (es. "Al lavoro · 1m 12s"). */
  footer?: ReactNode;
  onShowChanges?: () => void;
  onOpenFile?: (path: string) => void;
  onOpenTerminal?: () => void;
  renderProposal?: (proposal: ChatProposal) => ReactNode;
  reveal?: { key: string };
}

/**
 * Elenco dei messaggi nella colonna centrale. Oltre `VIRTUALIZE_FROM` blocchi
 * disegna solo quelli vicini alla parte visibile, con le altezze misurate.
 * Segue il fondo all'arrivo di nuovi messaggi solo se l'utente era gia' in fondo.
 */
export default function ChatMessageList({
  tabId,
  blocks,
  features,
  footer,
  onShowChanges,
  onOpenFile,
  onOpenTerminal,
  renderProposal,
  reveal,
}: Props) {
  const scrollRef = useRef<HTMLDivElement>(null);
  const atBottomRef = useRef(true);
  const heightsRef = useRef(new Map<string, number>());
  const [viewport, setViewport] = useState({ top: 0, height: 0 });
  const [, setMeasured] = useState(0);
  const virtual = blocks.length >= VIRTUALIZE_FROM;

  // Un solo osservatore per tutti i blocchi disegnati: le nuove altezze ridisegnano la finestra.
  const observerRef = useRef<ResizeObserver | null>(null);
  const frameRef = useRef(0);
  const revealed = useRef<typeof reveal>(undefined);
  useEffect(() => {
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver((entries) => {
      let changed = false;
      for (const entry of entries) {
        const key = (entry.target as HTMLElement).dataset.blockKey;
        const height = Math.round(entry.borderBoxSize?.[0]?.blockSize ?? entry.contentRect.height);
        if (key && heightsRef.current.get(key) !== height) {
          heightsRef.current.set(key, height);
          changed = true;
        }
      }
      if (changed && !frameRef.current) {
        frameRef.current = requestAnimationFrame(() => {
          frameRef.current = 0;
          setMeasured((n) => n + 1);
        });
      }
    });
    observerRef.current = observer;
    return () => {
      observer.disconnect();
      observerRef.current = null;
      cancelAnimationFrame(frameRef.current);
      frameRef.current = 0;
    };
  }, []);

  // Gli elementi osservati, per chiave: un blocco che esce dalla finestra non si osserva piu'.
  const trackedRef = useRef(new Map<string, HTMLDivElement>());
  const track = useCallback((key: string, el: HTMLDivElement | null) => {
    const tracked = trackedRef.current;
    const previous = tracked.get(key);
    if (previous && previous !== el) {
      observerRef.current?.unobserve(previous);
      tracked.delete(key);
    }
    if (el && previous !== el) {
      tracked.set(key, el);
      observerRef.current?.observe(el);
    }
  }, []);

  const keys = useMemo(() => blocks.map((b) => b.key), [blocks]);
  const heights = virtual ? blockHeights(keys, heightsRef.current) : [];
  const range = virtual
    ? variableWindow({
        heights,
        scrollTop: viewport.top,
        viewportHeight: viewport.height,
        overscanPx: OVERSCAN_PX,
      })
    : { start: 0, end: blocks.length, padTop: 0, padBottom: 0 };

  // Dopo ogni disegno: se l'utente era in fondo, ci resta (nuovi messaggi, altezze cambiate).
  useLayoutEffect(() => {
    const el = scrollRef.current;
    if (el && atBottomRef.current) el.scrollTop = el.scrollHeight;
  });

  const onScroll = () => {
    const el = scrollRef.current;
    if (!el) return;
    atBottomRef.current = isAtBottom(el.scrollTop, el.clientHeight, el.scrollHeight);
    if (virtual) setViewport({ top: el.scrollTop, height: el.clientHeight });
  };

  // La finestra conosce l'altezza del contenitore anche prima del primo scorrimento.
  useLayoutEffect(() => {
    const el = scrollRef.current;
    if (el && virtual) setViewport({ top: el.scrollTop, height: el.clientHeight });
  }, [virtual]);

  useLayoutEffect(() => {
    if (!reveal || revealed.current === reveal) return;
    const el = scrollRef.current;
    const index = keys.indexOf(reveal.key);
    if (!el || index < 0) return;
    atBottomRef.current = false;
    const row = trackedRef.current.get(reveal.key);
    if (row) {
      revealed.current = reveal;
      row.scrollIntoView({ block: "nearest" });
      row.focus({ preventScroll: true });
    } else if (virtual) {
      el.scrollTop = blockHeights(keys, heightsRef.current)
        .slice(0, index)
        .reduce((sum, height) => sum + height, 0);
      const { scrollTop: top, clientHeight: height } = el;
      setViewport((current) => (current.top === top && current.height === height ? current : { top, height }));
    }
  }, [keys, virtual, reveal, range.start, range.end]);

  return (
    <div
      ref={scrollRef}
      role="log"
      aria-label="Messaggi della chat"
      onScroll={onScroll}
      className="min-h-0 flex-1 overflow-y-auto"
    >
      <div className="mx-auto flex max-w-[760px] flex-col px-2 @[520px]:px-6 pb-5 pt-7">
        {range.padTop > 0 && <div aria-hidden="true" style={{ height: range.padTop }} />}
        {blocks.slice(range.start, range.end).map((block) => (
          <div
            key={block.key}
            ref={(el) => track(block.key, el)}
            data-block-key={block.key}
            tabIndex={block.kind === "proposal" ? -1 : undefined}
            className="flex flex-col rounded-md pb-4 focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring"
          >
            {block.kind === "proposal" ? (
              renderProposal?.(block.proposal)
            ) : (
              <ChatItemRow
                tabId={tabId}
                block={block}
                features={features}
                onShowChanges={onShowChanges}
                onOpenFile={onOpenFile}
                onOpenTerminal={onOpenTerminal}
              />
            )}
          </div>
        ))}
        {range.padBottom > 0 && <div aria-hidden="true" style={{ height: range.padBottom }} />}
        {footer}
      </div>
    </div>
  );
}
