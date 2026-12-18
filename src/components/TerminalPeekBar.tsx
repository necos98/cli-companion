import { X } from "lucide-react";
import { hideTerminalPeek } from "../app/actions/terminalPeek";

/** Intestazione del riquadro del terminale sotto la chat: cos'e', come si esce da tastiera, chiudi. */
export default function TerminalPeekBar({ tabId, agentName }: { tabId: string; agentName: string }) {
  return (
    <div className="absolute inset-x-0 top-[52%] flex h-7 items-center gap-2 border-y bg-pane-header pl-3 pr-1 text-xs text-text-secondary">
      <span className="min-w-0 truncate font-medium text-foreground">Terminale di {agentName}</span>
      <span className="ml-auto flex-none text-faint @max-[460px]:hidden">
        <kbd className="font-mono">F6</kbd> torna alla chat
      </span>
      <button
        type="button"
        onClick={() => hideTerminalPeek(tabId)}
        aria-label="Chiudi il riquadro del terminale"
        title="Chiudi il riquadro"
        className="grid h-6 w-6 flex-none place-items-center rounded-md hover:bg-surface-2 hover:text-foreground focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring"
      >
        <X className="h-3.5 w-3.5" aria-hidden="true" />
      </button>
    </div>
  );
}
