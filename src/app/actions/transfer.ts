// Esportare e importare la configurazione, e completare i workspace importati senza la loro cartella. Lo stato sta in
// `stores/transfer.ts`; qui l'I/O col backend.

import { Channel } from "@tauri-apps/api/core";
import type { TransferCloneProgress } from "../../bindings/TransferCloneProgress";
import type { TransferPlace } from "../../bindings/TransferPlace";
import { errorMessage, report } from "../../lib/errors";
import { noticeStore } from "../../lib/notices";
import { api } from "../../lib/tauri";
import { clonesToStart, importRequest } from "../../lib/transfer";
import type { ImportDraft } from "../../lib/transfer";
import { configStore } from "../../stores/config";
import { nextClone, transferStore } from "../../stores/transfer";
import type { TransferBusy } from "../../stores/transfer";
import { workspacesStore } from "../../stores/workspaces";
import { refreshDictationStatus } from "./dictation";
import { loadHeadroomSettings } from "./headroom";
import { refreshIntegrations } from "./integrations";
import { loadNotifySounds } from "./notifySounds";

/** Un'operazione della pagina, una alla volta; l'errore resta nello stato. */
async function runExclusive(busy: TransferBusy, scope: string, op: () => Promise<void>): Promise<void> {
  if (transferStore.getState().busy !== null) return;
  transferStore.started(busy);
  try {
    await op();
    transferStore.ended(null);
  } catch (e) {
    report(scope, e);
    transferStore.ended(errorMessage(e));
  }
}

/** Legge la configurazione e mostra cosa conterrà il file. */
export function prepareExport(): Promise<void> {
  return runExclusive("prepare", "preparazione dell'export", async () => {
    transferStore.exportPrepared(await api.transferExportPrepare());
  });
}

/** Salva l'export mostrato nel file che l'utente sceglie. */
export function saveExport(): Promise<void> {
  return runExclusive("save", "salvataggio dell'export", async () => {
    const { exported } = transferStore.getState();
    if (!exported) return;
    const path = await api.transferExportSave(exported.id);
    if (path !== null) transferStore.exportSaved(path);
  });
}

/** Fa scegliere un export e ne mostra l'anteprima: non cambia nulla. */
export function openImport(): Promise<void> {
  return runExclusive("open", "apertura dell'export", async () => {
    const preview = await api.transferImportOpen();
    if (preview === null) return;
    transferStore.importOpened(preview);
    void refreshPlan();
  });
}

/** Cambia una scelta sull'import aperto e ricalcola l'esito dei workspace. */
export function changeImport(change: (draft: ImportDraft) => ImportDraft): void {
  transferStore.draftChanged(change);
  void refreshPlan();
}

async function refreshPlan(): Promise<void> {
  const { opened } = transferStore.getState();
  if (!opened) return;
  const { draft, preview } = opened;
  try {
    transferStore.planned(draft, await api.transferImportPlan(preview.id, importRequest(draft)));
  } catch (e) {
    report("esito dell'import", e);
    transferStore.planFailed(draft, errorMessage(e));
  }
}

/** Applica l'import, poi clona uno alla volta i progetti scelti. */
export function applyImport(): Promise<void> {
  return runExclusive("apply", "import della configurazione", async () => {
    const { opened } = transferStore.getState();
    if (!opened?.plan || opened.planning) return;
    const { draft, plan, preview } = opened;
    const summary = await api.transferImportApply(preview.id, importRequest(draft));
    transferStore.imported(summary);
    await Promise.all([reloadConfiguration(), loadPendingWorkspaces()]);
    clonesToStart(draft, plan, summary).forEach(clonePending);
  });
}

/** Rilegge ciò che l'import può aver cambiato e che l'app tiene negli archivi; il resto lo legge chi lo mostra. */
async function reloadConfiguration(): Promise<void> {
  refreshDictationStatus();
  const config = async () => {
    const [settings, botSettings] = await Promise.all([api.getLaunchSettings(), api.getBotSettings()]);
    configStore.patch({ globalLaunch: settings.default_launch, showUsage: settings.show_usage, botSettings });
  };
  try {
    await Promise.all([
      reloadWorkspaces(),
      config(),
      refreshIntegrations(),
      loadHeadroomSettings(),
      loadNotifySounds(),
    ]);
  } catch (e) {
    report("lettura della configurazione importata", e, { notify: true });
  }
}

async function reloadWorkspaces(): Promise<void> {
  workspacesStore.loaded(await api.listWorkspaces());
}

export async function loadPendingWorkspaces(): Promise<void> {
  try {
    transferStore.pendingLoaded(await api.transferPendingList());
  } catch (e) {
    report("lettura dei workspace da completare", e);
    transferStore.pendingFailed(errorMessage(e));
  }
}

/** Un workspace completato o tolto cambia entrambi gli elenchi. */
async function pendingChanged(): Promise<void> {
  try {
    await Promise.all([reloadWorkspaces(), loadPendingWorkspaces()]);
  } catch (e) {
    report("aggiornamento dei workspace", e, { notify: true });
  }
}

/** Dà una cartella a un workspace da completare; rifiuta se non va bene. `false` = è vuota, ci si può clonare. */
export async function locatePending(id: string, place: TransferPlace): Promise<boolean> {
  const isComplete = await api.transferPendingLocate(id, place);
  transferStore.cloneChanged(id, null);
  await pendingChanged();
  return isComplete;
}

/** Toglie un workspace da quelli da completare: nessuna cartella viene toccata. */
export async function removePending(id: string): Promise<void> {
  try {
    await api.transferPendingRemove(id);
    transferStore.cloneChanged(id, null);
  } catch (e) {
    report("rimozione del workspace da completare", e, { notify: true });
  }
  await loadPendingWorkspaces();
}

/** Mette in coda il clone di un workspace da completare: se ne fa uno alla volta. */
export function clonePending(id: string): void {
  transferStore.cloneChanged(id, { phase: "queued" });
  void runNextClone();
}

async function runNextClone(): Promise<void> {
  const id = nextClone(transferStore.getState());
  if (id === null) return;
  transferStore.cloneChanged(id, { phase: "running", progress: null });
  const name = transferStore.getState().pending?.find((p) => p.id === id)?.name ?? "";
  const channel = new Channel<TransferCloneProgress>();
  channel.onmessage = (progress) => transferStore.cloneAdvanced(id, progress);
  try {
    await api.transferPendingClone(id, channel);
    transferStore.cloneChanged(id, null);
    noticeStore.push({ key: `transfer:cloned:${id}`, level: "success", text: `Progetto “${name}” clonato.` });
  } catch (e) {
    report(`clonazione di “${name}”`, e);
    transferStore.cloneChanged(id, { phase: "failed", error: errorMessage(e) });
  }
  await pendingChanged();
  void runNextClone();
}

/** Toglie il clone dalla coda o, se è in corso, lo ferma: l'esito lo scrive chi lo ha avviato. */
export function cancelClone(id: string): void {
  if (transferStore.getState().clones[id]?.phase === "queued") {
    transferStore.cloneChanged(id, null);
    return;
  }
  api.transferPendingCloneCancel(id).catch((e) => report("annullamento del clone", e, { notify: true }));
}
