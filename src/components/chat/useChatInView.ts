import { useEffect } from "react";
import { announceChatView } from "../../app/actions/chat";
import { terminalPeekStore } from "../../stores/terminalPeek";

/**
 * Tiene allineato il backend a ciò che il pannello mostra davvero, qualunque ne sia il motivo (selettore, dashboard
 * dei terminali, vista predefinita): con la chat in vista i permessi diventano schede, altrimenti li chiede l'agente
 * nel terminale. `null` = il tab non ha una chat.
 */
export function useChatInView(tabId: string, inView: boolean | null): void {
  useEffect(() => {
    if (inView === null) return;
    // Con il terminale per intero il riquadro sotto la chat non serve; tornando alla chat si riapre se c'è un'attesa.
    if (!inView) terminalPeekStore.forget(tabId);
    announceChatView(tabId, inView);
  }, [tabId, inView]);
}
