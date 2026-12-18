import { readImage } from "@tauri-apps/plugin-clipboard-manager";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { pastedImageName } from "../../lib/chatAttachments";
import { report } from "../../lib/errors";
import { createSerialQueue } from "../../lib/serialQueue";
import { api } from "../../lib/tauri";
import type { Attachment, AttachmentPreview, ChatControls, PermissionDecision } from "../../lib/tauri";
import type { PermissionMode } from "../../bindings/PermissionMode";
import { runtimeStore } from "../../stores/tabRuntime";
import { paneViewStore } from "../../stores/paneView";
import type { PaneView } from "../../stores/paneView";
import { tabsStore } from "../../stores/tabs";
import { chatSendsStore } from "../../stores/chatSends";
import { StartupAborted } from "../../lib/chatStartup";
import { chatKeeper } from "../chatKeeper";
import { startupMonitor } from "../startupMonitor";
import { launchChatDraft } from "./chatLaunch";

async function connectNewChat(tabId: string, agentId: string): Promise<void> {
  const unsubscribe = chatKeeper.subscribe(tabId, agentId, () => undefined);
  try {
    for (let attempt = 0; attempt < 30 && tabsStore.get(tabId); attempt += 1) {
      if (chatKeeper.get(tabId).status === "ready") return;
      chatKeeper.retry(tabId);
      await new Promise<void>((resolve) => setTimeout(resolve, 500));
    }
    throw new Error(chatKeeper.get(tabId).error ?? "Apertura della chat non riuscita.");
  } finally {
    unsubscribe();
  }
}

/**
 * Invia un messaggio all'agente del tab, con gli allegati gia' nello staging
 * (`attachmentIds`). Se l'agente non ha ancora cominciato la sessione lo trattiene, e
 * l'utente puo' annullarlo. Ritorna true a invio riuscito; un errore e' mostrato
 * all'utente (testo e allegati restano nel composer).
 */
export async function sendChatMessage(
  tabId: string,
  text: string,
  attachmentIds: readonly string[] = [],
): Promise<boolean> {
  const signal = chatSendsStore.begin(tabId);
  if (!signal) return false;
  try {
    const tab = tabsStore.get(tabId);
    if (tab?.pendingLaunch && tab.agentId) {
      await launchChatDraft(tabId);
      await connectNewChat(tabId, tab.agentId);
    }
    const starting = startupMonitor.isStarting(tabId);
    if (starting) {
      // L'agente puo' essere fermo su un dialogo: il messaggio resta nel composer finche' e' pronto.
      chatSendsStore.phase(tabId, "held");
      await startupMonitor.ready(tabId, signal);
      chatSendsStore.phase(tabId, "sending");
    }
    const first = tabsStore.get(tabId)?.awaitingFirstMessage === true;
    await api.chatSend(tabId, text, attachmentIds, first || starting);
    if (first) tabsStore.updateTab(tabId, { awaitingFirstMessage: false });
    // Come l'Invio nel terminale: l'agente ora lavora.
    runtimeStore.userInput(tabId, true);
    return true;
  } catch (e) {
    // Annullato dall'utente, o la chat dice gia' perche' la sessione e' finita.
    if (!(e instanceof StartupAborted)) report("invio del messaggio", e, { notify: true });
    return false;
  } finally {
    chatSendsStore.end(tabId);
  }
}

export function interruptChat(tabId: string): void {
  void api.chatInterrupt(tabId).catch((e) => report("interruzione dell'agente", e, { notify: true }));
}

export function replyChatPermission(tabId: string, permissionId: string, decision: PermissionDecision): void {
  void api
    .chatReplyPermission(tabId, permissionId, decision)
    // Come la risposta al dialogo nel terminale: l'agente riprende a lavorare.
    .then(() => runtimeStore.userInput(tabId, true))
    .catch((e) => report("risposta al permesso", e, { notify: true }));
}

/**
 * Sceglie la vista (Terminale o Chat) del pannello di un tab nel suo workspace.
 * Al backend la comunica il pannello (`useChatInView`), che sa cosa mostra davvero.
 */
export function choosePaneView(tabId: string, view: PaneView): void {
  paneViewStore.choose(tabId, view);
}

/** Un annuncio alla volta per tab: l'ultimo inviato deve essere anche l'ultimo applicato. */
const chatViews = createSerialQueue();

/**
 * Dice al backend se la chat del tab e' in vista: solo allora le richieste di
 * permesso diventano card, altrimenti l'agente le mostra nel terminale.
 */
export function announceChatView(tabId: string, visible: boolean): void {
  chatViews.run(tabId, () => api.chatSetView(tabId, visible)).catch((e) => report("cambio di vista della chat", e));
}

// fase 4a: chat — controlli del composer e allegati.

/**
 * I controlli del composer dell'agente nell'ambiente del tab. Nessuna copia qui: modelli e
 * livelli li legge l'agente e il backend li tiene un'ora, cosi' aprire una chat dopo l'ora li
 * rilegge.
 */
export function loadChatControls(agentId: string, tabId: string, workspaceId?: string | null): Promise<ChatControls> {
  return api.chatControls(agentId, tabId, workspaceId);
}

export async function setChatModel(tabId: string, model: string): Promise<boolean> {
  try {
    await api.chatSetModel(tabId, model);
    return true;
  } catch (e) {
    report("cambio di modello", e, { notify: true });
    return false;
  }
}

export async function setChatEffort(tabId: string, effort: string): Promise<boolean> {
  try {
    await api.chatSetEffort(tabId, effort);
    return true;
  } catch (e) {
    report("cambio di ragionamento", e, { notify: true });
    return false;
  }
}

export async function setChatMode(tabId: string, mode: PermissionMode): Promise<boolean> {
  try {
    await api.chatSetMode(tabId, mode);
    return true;
  } catch (e) {
    report("cambio di modalità", e, { notify: true });
    return false;
  }
}

/** I byte di un file in base64 (senza il prefisso `data:`). */
function fileToBase64(file: Blob): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onerror = () => reject(reader.error ?? new Error("lettura del file non riuscita"));
    reader.onload = () => {
      const url = String(reader.result ?? "");
      resolve(url.slice(url.indexOf(",") + 1));
    };
    reader.readAsDataURL(file);
  });
}

/** Mette nello staging un file incollato o trascinato. */
export async function stageBlob(name: string, blob: Blob): Promise<Attachment> {
  return api.attachmentsStageBytes(name, await fileToBase64(blob));
}

/** Mette nello staging un file scelto con il dialog. */
export function stagePath(path: string): Promise<Attachment> {
  return api.attachmentsStageFile(path);
}

/** I file scelti con il dialog del sistema (piu' di uno); vuoto se l'utente annulla. */
export async function pickAttachmentPaths(): Promise<string[]> {
  const chosen = await openDialog({ multiple: true, directory: false, title: "Allega file o immagini" });
  if (chosen === null) return [];
  return Array.isArray(chosen) ? chosen : [chosen];
}

/** L'immagine negli appunti come PNG; null se gli appunti non hanno un'immagine. */
export async function clipboardImage(): Promise<{ name: string; blob: Blob } | null> {
  let image: Awaited<ReturnType<typeof readImage>>;
  try {
    image = await readImage();
  } catch {
    return null;
  }
  const [rgba, size] = await Promise.all([image.rgba(), image.size()]);
  const canvas = document.createElement("canvas");
  canvas.width = size.width;
  canvas.height = size.height;
  const ctx = canvas.getContext("2d");
  if (!ctx) return null;
  ctx.putImageData(new ImageData(new Uint8ClampedArray(rgba), size.width, size.height), 0, 0);
  const blob = await new Promise<Blob | null>((resolve) => canvas.toBlob(resolve, "image/png"));
  return blob ? { name: pastedImageName(new Date()), blob } : null;
}

/** Toglie dallo staging gli allegati rimossi dal composer (un errore va solo nel log). */
export function discardStaged(ids: readonly string[]): void {
  if (ids.length > 0) void api.attachmentsDiscard(ids).catch((e) => report("rimozione dell'allegato", e));
}

const previewCache = new Map<string, Promise<string>>();
/** Anteprime tenute in memoria: le piu' vecchie escono per prime. */
const PREVIEW_CACHE_MAX = 60;

const dataUrl = (p: AttachmentPreview) => `data:${p.mime};base64,${p.data_base64}`;

/** L'anteprima (data URL) di un'immagine nello staging (`session` null) o gia' inviata. */
export function attachmentPreview(session: string | null, id: string): Promise<string> {
  const key = `${session ?? ""}/${id}`;
  let pending = previewCache.get(key);
  if (!pending) {
    pending = api.attachmentsPreview(session, id).then(dataUrl);
    pending.catch(() => previewCache.delete(key));
    previewCache.set(key, pending);
    if (previewCache.size > PREVIEW_CACHE_MAX) {
      const oldest = previewCache.keys().next().value;
      if (oldest !== undefined) previewCache.delete(oldest);
    }
  }
  return pending;
}
