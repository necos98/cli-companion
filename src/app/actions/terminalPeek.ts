import { answerStartupDialog } from "../../lib/chatStartup";
import { report } from "../../lib/errors";
import { api } from "../../lib/tauri";
import { paneHandles } from "../../lib/terminalScreen";
import { terminalPeekStore } from "../../stores/terminalPeek";
import { launchedChatAgent } from "../startupMonitor";

/** Apre il riquadro del terminale sotto la chat e gli da' la tastiera. */
export function showTerminalPeek(tabId: string): void {
  terminalPeekStore.toggle(tabId, true);
  // Dopo il disegno: finche' il riquadro e' chiuso il terminale non puo' ricevere il fuoco.
  requestAnimationFrame(() => paneHandles.of(tabId).focusTerminal?.());
}

/** Chiude il riquadro e torna a scrivere nella chat. */
export function hideTerminalPeek(tabId: string): void {
  terminalPeekStore.toggle(tabId, false);
  requestAnimationFrame(() => paneHandles.of(tabId).focusComposer?.());
}

/**
 * Risponde al dialogo di avvio sullo schermo del tab. Se non riesce lo dice e mostra il
 * terminale, dove si puo' sempre rispondere.
 */
export async function answerStartup(tabId: string, choice: string): Promise<void> {
  const agentId = launchedChatAgent(tabId);
  if (agentId === null) return;
  try {
    await answerStartupDialog({
      screen: () => paneHandles.of(tabId).screen?.() ?? null,
      step: (screen) => api.chatStartupAnswer(tabId, agentId, choice, screen),
      wait: (ms) => new Promise((resolve) => setTimeout(resolve, ms)),
    });
  } catch (e) {
    report("risposta all'agente", e, { notify: true });
    terminalPeekStore.toggle(tabId, true);
  }
}
