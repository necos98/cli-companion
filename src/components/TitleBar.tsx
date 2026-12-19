import { memo, useEffect, useState } from "react";
import { Search, Sparkles } from "lucide-react";
import { appWindow } from "../lib/appWindow";
import type { AppWindow } from "../lib/appWindow";
import { report } from "../lib/errors";
import { startSubscription } from "../lib/subscription";
import { toggleAssistant } from "../app/actions/assistant";
import { openPalette } from "../app/actions/view";
import { useStore } from "../hooks/useStore";
import { cn } from "../lib/utils";
import { assistantStore } from "../stores/assistant";
import VoiceIndicator from "./assistant/VoiceIndicator";
import Logo from "./Logo";

/** Esegue un'azione sulla finestra; fuori da Tauri (anteprima nel browser) non fa nulla. */
function withWindow(fn: (w: AppWindow) => Promise<unknown>) {
  const win = appWindow();
  if (win) void fn(win).catch((e) => report("azione sulla finestra", e));
}

const CTRL =
  "flex w-[44px] items-center justify-center text-faint transition-colors hover:bg-surface hover:text-foreground";

/** Segue lo stato di massimizzazione della finestra, per scambiare l'icona. */
function useMaximized(): boolean {
  const [maximized, setMaximized] = useState(false);
  useEffect(() => {
    const win = appWindow();
    if (!win) return;
    let cancelled = false;
    const sync = () => {
      void win
        .isMaximized()
        .then((m) => {
          if (!cancelled) setMaximized(m);
        })
        .catch((e) => report("lettura dello stato della finestra", e));
    };
    sync();
    const stop = startSubscription(
      () => win.onResized(sync),
      (e) => report("ascolto del ridimensionamento della finestra", e),
    );
    return () => {
      cancelled = true;
      stop();
    };
  }, []);
  return maximized;
}

/**
 * Barra del titolo personalizzata (la finestra non ha decorazioni native): logo e nome, al centro il campo
 * "Cerca o esegui un comando" che apre la palette, a destra l'assistente e i controlli della finestra. Le zone libere sono
 * `data-tauri-drag-region` (trascinamento + doppio clic = massimizza); i controlli interattivi no.
 */
function TitleBar() {
  const maximized = useMaximized();
  const assistantOpen = useStore(assistantStore, (s) => s.open);

  return (
    <header
      data-tauri-drag-region
      className="flex h-10 flex-shrink-0 select-none items-center gap-3 border-b bg-base pl-3.5"
    >
      <div data-tauri-drag-region className="flex w-[250px] flex-shrink-0 items-center gap-2">
        <Logo size={18} className="pointer-events-none" />
        <span className="pointer-events-none text-[13px] font-semibold tracking-tight">cli-companion</span>
      </div>

      <div data-tauri-drag-region className="flex min-w-0 flex-1 justify-center">
        <button
          type="button"
          onClick={openPalette}
          className="flex h-7 w-full max-w-[460px] items-center gap-2 rounded-[7px] border bg-pane-area px-2.5 text-[12.5px] text-faint transition-colors hover:border-border-strong hover:text-text-secondary focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring"
        >
          <Search className="h-3.5 w-3.5 flex-shrink-0" aria-hidden="true" />
          <span className="truncate">Cerca o esegui un comando</span>
        </button>
      </div>

      <VoiceIndicator />
      <button
        type="button"
        aria-pressed={assistantOpen}
        title="Assistente (Ctrl+Maiusc+A)"
        onClick={toggleAssistant}
        className={cn(
          "flex h-7 flex-shrink-0 items-center gap-1.5 rounded-[7px] px-2 text-[12.5px] text-text-secondary transition-colors hover:bg-surface hover:text-foreground focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring",
          assistantOpen && "bg-surface-2 text-foreground",
        )}
      >
        <Sparkles className="h-3.5 w-3.5" aria-hidden="true" />
        Assistente
      </button>

      <div className="flex items-stretch self-stretch">
        <button
          type="button"
          aria-label="Riduci a icona"
          title="Riduci a icona"
          onClick={() => withWindow((w) => w.minimize())}
          className={CTRL}
        >
          <svg width="12" height="12" viewBox="0 0 12 12" aria-hidden="true">
            <path d="M1 6h10" stroke="currentColor" strokeWidth="1" />
          </svg>
        </button>
        <button
          type="button"
          aria-label={maximized ? "Ripristina" : "Ingrandisci"}
          title={maximized ? "Ripristina" : "Ingrandisci"}
          onClick={() => withWindow((w) => w.toggleMaximize())}
          className={CTRL}
        >
          {maximized ? (
            <svg width="12" height="12" viewBox="0 0 12 12" aria-hidden="true">
              <rect x="1.5" y="3.5" width="7" height="7" fill="none" stroke="currentColor" strokeWidth="1" />
              <path d="M3.5 3.5v-2h7v7h-2" fill="none" stroke="currentColor" strokeWidth="1" />
            </svg>
          ) : (
            <svg width="12" height="12" viewBox="0 0 12 12" aria-hidden="true">
              <rect x="1.5" y="1.5" width="9" height="9" fill="none" stroke="currentColor" strokeWidth="1" />
            </svg>
          )}
        </button>
        {/* close() passa dal flusso onCloseRequested di App (salvataggio
            sessione e scrollback), mai destroy() diretto. */}
        <button
          type="button"
          aria-label="Chiudi"
          title="Chiudi"
          onClick={() => withWindow((w) => w.close())}
          className="flex w-[44px] items-center justify-center text-faint transition-colors hover:bg-[#e81123] hover:text-white"
        >
          <svg width="12" height="12" viewBox="0 0 12 12" aria-hidden="true">
            <path d="M1.5 1.5l9 9M10.5 1.5l-9 9" stroke="currentColor" strokeWidth="1" />
          </svg>
        </button>
      </div>
    </header>
  );
}

export default memo(TitleBar);
