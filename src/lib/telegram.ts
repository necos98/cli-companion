// Testi e regole della pagina App › Telegram. Funzioni pure, importabili dai test `node --test`.

import type { TelegramAccount } from "../bindings/TelegramAccount.ts";
import type { TelegramAlerts } from "../bindings/TelegramAlerts.ts";
import type { TelegramHealth } from "../bindings/TelegramHealth.ts";
import type { TelegramPairing } from "../bindings/TelegramPairing.ts";
import type { TelegramPairingEnd } from "../bindings/TelegramPairingEnd.ts";
import type { TelegramStatus } from "../bindings/TelegramStatus.ts";

export const BOTFATHER_URL = "https://t.me/BotFather";

/** Tono del pallino di stato (`.status-dot`). */
export type HealthTone = "run" | "ok" | "wait" | "err" | "idle";

export const HEALTH_TEXTS: Record<TelegramHealth, { label: string; tone: HealthTone; help?: string }> = {
  off: { label: "Spento", tone: "idle" },
  connecting: { label: "Collegamento in corso…", tone: "run" },
  online: { label: "In ascolto", tone: "ok" },
  offline: { label: "Telegram non risponde", tone: "wait", help: "Riprovo da solo appena torna la connessione." },
  busy_elsewhere: {
    label: "Bot in uso altrove",
    tone: "wait",
    help: "Un altro programma legge i messaggi di questo bot. Chiudilo, o crea un bot solo per cli-companion.",
  },
  token_rejected: {
    label: "Token non più valido",
    tone: "err",
    help: "Il token è stato revocato. Chiedine uno nuovo a BotFather con /token e inseriscilo qui sotto.",
  },
  token_unavailable: {
    label: "Token non disponibile",
    tone: "err",
    help: "Il portachiavi del sistema non restituisce il token. Riavvia l'app o inseriscilo di nuovo.",
  },
};

export const ALERT_TEXTS: Record<keyof TelegramAlerts, { title: string; help: string }> = {
  task_done: { title: "Task finito", help: "Un worker ha consegnato il lavoro." },
  task_failed: { title: "Task fallito", help: "Esclusi quelli che fermi tu." },
  question: { title: "Domanda di un worker", help: "Serve una tua risposta per andare avanti." },
  waiting: { title: "Worker in attesa", help: "Chiede un permesso, o si è fermato senza consegnare." },
  proposal: { title: "Nuova proposta", help: "Task, impostazioni o modifiche al Progetto da approvare." },
};

export const PAIRING_END_TEXTS: Record<TelegramPairingEnd, string> = {
  expired: "Il codice è scaduto. Creane uno nuovo.",
  too_many_attempts: "Troppi codici sbagliati: quello vecchio non vale più. Creane uno nuovo.",
};

/** Il token salvato non funziona: la pagina chiede quello nuovo. */
export function needsToken(status: TelegramStatus): boolean {
  return status.bot === null || status.health === "token_rejected" || status.health === "token_unavailable";
}

/** Link che apre la chat con il bot e gli manda il codice con un tocco. */
export function pairingLink(bot: string, code: string): string {
  return `https://t.me/${bot}?start=${code}`;
}

/** Chi è un account, com'è scritto su Telegram: nome, nome utente e id. */
export function accountLabel(account: TelegramAccount): string {
  const username = account.username ? ` (@${account.username})` : "";
  return `${account.name || "Senza nome"}${username} · id ${account.user_id}`;
}

/** Millisecondi alla scadenza dell'abbinamento, mai negativi. */
export function msToExpiry(pairing: TelegramPairing, now: number): number {
  return Math.max(0, pairing.expires_at - now);
}
