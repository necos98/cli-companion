// Collegamento con Telegram (App › Telegram). Il token si passa al backend e non si conserva qui.

import { api } from "../../lib/tauri";
import { errorMessage, report } from "../../lib/errors";
import type { TelegramAlerts } from "../../bindings/TelegramAlerts";
import type { TelegramStatus } from "../../bindings/TelegramStatus";
import { telegramStore } from "../../stores/telegram";
import { trackSave } from "./settingsSave";

/** Chiave di coda delle modifiche al collegamento. */
const TELEGRAM_SAVE_KEY = "telegram";

/** Rilegge lo stato: all'apertura della pagina e quando scade un abbinamento. */
export function refreshTelegram(): void {
  api.telegramStatus().then(telegramStore.statusReceived, (e) => {
    report("lettura del collegamento con Telegram", e);
    telegramStore.loadFailed(errorMessage(e));
  });
}

function change(scope: string, op: () => Promise<TelegramStatus>): Promise<boolean> {
  return trackSave(scope, async () => telegramStore.statusReceived(await op()), TELEGRAM_SAVE_KEY);
}

/** Prova il token e collega il bot; `true` se è riuscito. */
export const connectTelegram = (token: string) =>
  change("collegamento del bot Telegram", () => api.telegramConnect(token));

export const disconnectTelegram = () => change("scollegamento di Telegram", api.telegramDisconnect);

export const startTelegramPairing = () => change("abbinamento con Telegram", api.telegramPairingStart);

export const cancelTelegramPairing = () => change("annullamento dell'abbinamento", api.telegramPairingCancel);

export const confirmTelegramPairing = (userId: number) =>
  change("conferma dell'abbinamento", () => api.telegramPairingConfirm(userId));

export const changeTelegramAlerts = (patch: Partial<TelegramAlerts>) =>
  change("salvataggio degli avvisi di Telegram", () => {
    const current = telegramStore.getState().status?.alerts;
    if (!current) throw new Error("avvisi di Telegram non ancora letti");
    return api.telegramAlertsSet({ ...current, ...patch });
  });

/** Accende o spegne le decisioni sui permessi da Telegram. */
export const changeTelegramPermissions = (enabled: boolean) =>
  change("permessi da Telegram", () => api.telegramRemotePermissionsSet(enabled));

/** Accende o spegne la chat con le sessioni aperte da Telegram. */
export const changeTelegramChat = (enabled: boolean) =>
  change("chat da Telegram", () => api.telegramRemoteChatSet(enabled));

/** Manda il messaggio di prova; restituisce l'errore da mostrare, `null` se è partito. */
export async function sendTelegramTest(): Promise<string | null> {
  try {
    telegramStore.statusReceived(await api.telegramSendTest());
    return null;
  } catch (e) {
    report("messaggio di prova su Telegram", e);
    return errorMessage(e);
  }
}
