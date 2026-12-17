// Notifica di sistema Windows (plugin ufficiale tauri-plugin-notification).
// Fuori da agents.ts perche' importa Tauri: i test node non lo caricano.

import { api } from "./tauri";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { isPermissionGranted, requestPermission, sendNotification } from "@tauri-apps/plugin-notification";
import type { CompletionTarget } from "./completionNotifications";

/** `true` se la finestra dell'app ha il focus (altrimenti: notifica di sistema). */
async function appHasFocus(): Promise<boolean> {
  try {
    return await getCurrentWindow().isFocused();
  } catch {
    return document.hasFocus();
  }
}

/** Notifica del plugin ufficiale (senza click), chiedendo il permesso la prima volta. */
async function sendWithPlugin(title: string, body: string): Promise<boolean> {
  let granted = await isPermissionGranted();
  if (!granted) granted = (await requestPermission()) === "granted";
  if (granted) sendNotification({ title, body });
  return granted;
}

/**
 * Notifica di sistema senza tab associato (nessun click: il toast cliccabile
 * porta a un tab). Mostrata solo se la finestra non e' in primo piano.
 */
export async function notifyPlainIfUnfocused(title: string, body: string): Promise<void> {
  try {
    if (await appHasFocus()) return;
    await sendWithPlugin(title, body);
  } catch {
    // Notifiche non disponibili.
  }
}

/**
 * Mostra una notifica di sistema se la finestra non e' in primo piano.
 * Sicura da chiamare ovunque: permessi negati o plugin assente = nessun errore.
 */
export async function notifyIfUnfocused(tabId: string, title: string, body: string): Promise<void> {
  try {
    if (await appHasFocus()) return;
    try {
      // Toast cliccabile (Windows): il click porta al tab. Altrove errore.
      await api.showAgentNotification(tabId, title, body);
      return;
    } catch {
      // Non disponibile: plugin ufficiale, senza click.
    }
    await sendWithPlugin(title, body);
  } catch {
    // Notifiche non disponibili: il suono resta come segnale.
  }
}

/** Mostra il toast di sistema a finestra in secondo piano. */
export async function notifyCompletionIfUnfocused(
  target: CompletionTarget,
  title: string,
  body: string,
): Promise<boolean> {
  try {
    if (await appHasFocus()) return false;
    try {
      await api.showCompletionNotification(target, title, body);
      return true;
    } catch {
      return await sendWithPlugin(title, body);
    }
  } catch {
    return false;
  }
}
