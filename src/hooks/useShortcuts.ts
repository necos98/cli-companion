import { useEffect } from "react";
import { toggleAssistant } from "../app/actions/assistant";
import { stepDashboardPane } from "../app/actions/dashboard";
import { toggleMaximizeActivePane, toggleManager } from "../app/actions/view";
import { pressVoice, releaseVoice } from "../app/actions/voice";
import { layoutStore, viewWorkspaceId } from "../stores/layout";
import { navStore } from "../stores/nav";
import { modalOpen, uiStore } from "../stores/ui";
import { dashboardShown } from "../stores/view";
import { voiceStore } from "../stores/voice";

/** Ctrl+Maiusc+<key> senza altri modificatori. */
function isChord(e: KeyboardEvent, key: string): boolean {
  return e.ctrlKey && e.shiftKey && !e.altKey && !e.metaKey && e.key.toLowerCase() === key;
}

/** Ascolta la tastiera in fase di cattura, così xterm non vede il tasto. */
function useCaptureShortcut(handler: (e: KeyboardEvent) => void): void {
  useEffect(() => {
    window.addEventListener("keydown", handler, true);
    return () => window.removeEventListener("keydown", handler, true);
  }, [handler]);
}

/** Ctrl+Maiusc+B: apre la sezione Task del workspace mostrato, o torna alle sue Sessioni. */
function onToggleManagerKey(e: KeyboardEvent): void {
  if (!isChord(e, "b")) return;
  // Con un dialogo aperto la scorciatoia non fa nulla.
  if (modalOpen(uiStore.getState())) return;
  e.preventDefault();
  e.stopPropagation();
  const id = viewWorkspaceId(layoutStore.getState());
  if (id) toggleManager(id);
}

/** Ctrl+Maiusc+M: massimizza/ripristina il pannello attivo della vista mostrata. Niente Esc: serve alle CLI. */
function onToggleMaximizeKey(e: KeyboardEvent): void {
  if (!isChord(e, "m")) return;
  e.preventDefault();
  e.stopPropagation();
  toggleMaximizeActivePane();
}

/**
 * Ctrl+Maiusc+PagGiù e +PagSu, solo nella dashboard: il terminale dopo o prima. Altrove il tasto resta al terminale,
 * che qui scorre comunque con Maiusc+PagSu e Maiusc+PagGiù.
 */
function onStepPaneKey(e: KeyboardEvent): void {
  const next = isChord(e, "pagedown");
  if (!next && !isChord(e, "pageup")) return;
  if (!dashboardShown(navStore.getState()) || modalOpen(uiStore.getState())) return;
  e.preventDefault();
  e.stopPropagation();
  stepDashboardPane(next ? 1 : -1);
}

/** Ctrl+Maiusc+A: apre o chiude il pannello dell'assistente, da ogni pagina. */
function onToggleAssistantKey(e: KeyboardEvent): void {
  if (!isChord(e, "a") || modalOpen(uiStore.getState())) return;
  e.preventDefault();
  e.stopPropagation();
  toggleAssistant();
}

/**
 * Ctrl+Maiusc+Spazio: avvia o chiude la conversazione a voce, da ogni pagina. Con "Tieni premuto per parlare" ascolta
 * finché non si rilascia lo spazio. La stessa combinazione, se l'utente vuole, vale con l'app in secondo piano.
 */
function onVoiceKey(e: KeyboardEvent): void {
  if (!isChord(e, " ")) return;
  // Un dialogo aperto non impedisce di spegnere il microfono.
  if (modalOpen(uiStore.getState()) && voiceStore.getState().phase === "off") return;
  e.preventDefault();
  e.stopPropagation();
  if (!e.repeat) pressVoice();
}

/** Rilasciare lo spazio, o lasciare la finestra, finisce la frase. */
function watchVoiceRelease(): () => void {
  const onKeyUp = (e: KeyboardEvent) => {
    if (e.key === " ") releaseVoice();
  };
  window.addEventListener("keyup", onKeyUp, true);
  window.addEventListener("blur", releaseVoice);
  return () => {
    window.removeEventListener("keyup", onKeyUp, true);
    window.removeEventListener("blur", releaseVoice);
  };
}

/**
 * Scorciatoie globali: Ctrl+Maiusc+B (sezione Task), +M (massimizza), +A (assistente), +Spazio (conversazione a voce),
 * +PagGiù e +PagSu (dashboard dei terminali).
 */
export function useShortcuts(): void {
  useCaptureShortcut(onToggleManagerKey);
  useCaptureShortcut(onToggleMaximizeKey);
  useCaptureShortcut(onStepPaneKey);
  useCaptureShortcut(onToggleAssistantKey);
  useCaptureShortcut(onVoiceKey);
  useEffect(watchVoiceRelease, []);
}
