// Disponibilita' della vista Chat di un tab: dipende solo da cio' che il
// profilo dell'agente dichiara (mai da un agente in particolare).

import type { AgentProfile } from "../bindings/AgentProfile.ts";
import type { Capability } from "../bindings/Capability.ts";

/** Capability che un'integrazione dichiara se espone la chat di una sessione. */
const CHAT_CAPABILITY: Capability = "chat-bridge";

/** Campi di `AgentProfile` usati per la chat. */
export type ChatProfileLike = Pick<AgentProfile, "agent_id" | "capabilities">;

/** Vero se l'agente del tab (id noto) ha un profilo che dichiara la chat. */
export function chatAvailable(profiles: readonly ChatProfileLike[], agentId: string | null): boolean {
  if (agentId === null) return false;
  return profiles.find((p) => p.agent_id === agentId)?.capabilities.includes(CHAT_CAPABILITY) ?? false;
}
