// Cio' che un terminale mostra, riga per riga, e i terminali montati a cui chiederlo.
// Logica pura: di xterm si usa solo la forma del buffer, cosi' si prova con uno finto.

/** Righe lette al massimo, dal fondo. */
const MAX_LINES = 200;

/** La parte del buffer di xterm che si legge. */
export interface ScreenBuffer {
  /** Prima riga dello schermo (sopra c'e' la cronologia). */
  readonly baseY: number;
  readonly cursorY: number;
  readonly length: number;
  getLine(y: number): { translateToString(trimRight?: boolean): string } | undefined;
}

/**
 * Le righe scritte da `launchLine` in poi (la riga in cui e' stato scritto il comando di avvio):
 * cio' che c'era prima, come la cronologia ripristinata, non riguarda l'agente. Se il programma ha
 * ripulito lo schermo, o quella riga non c'e' piu', vale lo schermo.
 */
export function screenLines(buffer: ScreenBuffer, launchLine: number | null): string[] {
  const cursor = buffer.baseY + buffer.cursorY;
  const start = launchLine !== null && launchLine >= 0 && launchLine <= cursor ? launchLine : buffer.baseY;
  const lines: string[] = [];
  for (let y = Math.max(start, buffer.length - MAX_LINES); y < buffer.length; y += 1) {
    lines.push(buffer.getLine(y)?.translateToString(true) ?? "");
  }
  while (lines.length > 0 && lines[lines.length - 1] === "") lines.pop();
  return lines;
}

/** Cio' che il resto dell'app puo' chiedere al pannello di un tab, finche' e' montato. */
export interface PaneHandles {
  /** Le righe del terminale dall'avvio dell'agente. */
  screen: () => string[];
  focusTerminal: () => void;
  focusComposer: () => void;
  /** Scorre la pagina quanto basta a vedere il pannello. */
  reveal: () => void;
}

/** I pannelli montati, per tab: ogni parte registra cio' che sa fare. */
export function createPaneHandles() {
  const panes = new Map<string, Partial<PaneHandles>>();
  return {
    /** Ritorna come togliere proprio queste voci (non quelle di chi le ha sostituite). */
    register(tabId: string, handles: Partial<PaneHandles>): () => void {
      panes.set(tabId, { ...panes.get(tabId), ...handles });
      return () => {
        const left = Object.entries(panes.get(tabId) ?? {}).filter(
          ([name, handle]) => handles[name as keyof PaneHandles] !== handle,
        );
        if (left.length > 0) panes.set(tabId, Object.fromEntries(left));
        else panes.delete(tabId);
      };
    },
    of: (tabId: string): Partial<PaneHandles> => panes.get(tabId) ?? {},
  };
}

export const paneHandles = createPaneHandles();
