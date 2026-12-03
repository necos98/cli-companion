import { useMemo } from "react";
import { clipLine, gutterDigits, splitLines } from "../../lib/filePreview";
import { useWindowedList } from "../../hooks/useWindowedList";

/** Altezza fissa di ogni riga di codice: serve alla virtualizzazione. */
const LINE_HEIGHT = 16;
/** Righe disegnate oltre quelle visibili, sopra e sotto. */
const OVERSCAN_LINES = 20;
/** Spazio della colonna dei numeri oltre le cifre (margini a sinistra e a destra), in `ch`. */
const GUTTER_PADDING_CH = 3;

/**
 * Testo di un file con i numeri di riga, in monospazio e senza colori. Virtualizzato (righe di
 * altezza fissa, senza a capo automatico): un file da migliaia di righe disegna solo quelle visibili.
 * La colonna dei numeri resta ferma scorrendo in orizzontale.
 */
export default function FileCodeView({ text }: { text: string }) {
  const lines = useMemo(() => splitLines(text), [text]);
  const { scrollerRef, range, onScroll } = useWindowedList(lines.length, LINE_HEIGHT, OVERSCAN_LINES);
  const gutterWidth = `${gutterDigits(lines.length) + GUTTER_PADDING_CH}ch`;

  const visible = [];
  for (let index = range.start; index < Math.min(range.end, lines.length); index++) {
    visible.push(
      <div key={index} className="flex" style={{ height: LINE_HEIGHT }}>
        <span
          aria-hidden="true"
          className="sticky left-0 flex-shrink-0 select-none bg-background pr-2 text-right text-faint"
          style={{ width: gutterWidth }}
        >
          {index + 1}
        </span>
        <span className="whitespace-pre pr-3">{clipLine(lines[index])}</span>
      </div>,
    );
  }

  return (
    <div
      ref={scrollerRef}
      role="region"
      aria-label="Contenuto del file"
      tabIndex={0}
      onScroll={onScroll}
      className="min-h-0 flex-1 overflow-auto font-mono text-[11px] text-foreground [tab-size:4] focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-inset focus-visible:ring-ring"
      style={{ lineHeight: `${LINE_HEIGHT}px` }}
    >
      <div
        className="w-max min-w-full"
        style={{
          paddingTop: range.start * LINE_HEIGHT,
          paddingBottom: Math.max(0, lines.length - range.end) * LINE_HEIGHT,
        }}
      >
        {visible}
      </div>
    </div>
  );
}
