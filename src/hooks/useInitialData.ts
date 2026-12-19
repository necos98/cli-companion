import { useEffect } from "react";
import { getVersion } from "@tauri-apps/api/app";
import { refreshDictationStatus } from "../app/actions/dictation";
import { refreshVoiceStatus } from "../app/actions/voice";
import { loadHeadroomSettings } from "../app/actions/headroom";
import { loadNotifySounds } from "../app/actions/notifySounds";
import { api } from "../lib/tauri";
import { ignoreError, report } from "../lib/errors";
import { configStore } from "../stores/config";
import { workspacesStore } from "../stores/workspaces";

/**
 * Dati letti una volta all'avvio e scritti negli archivi: workspace, profili
 * degli agenti, impostazioni degli avvii, suoni di notifica, dettatura e versione dell'app.
 */
export function useInitialData(): void {
  useEffect(() => {
    api
      .agentProfiles()
      .then((agentProfiles) => configStore.patch({ agentProfiles }))
      .catch((e) => report("caricamento dei profili degli agenti", e, { notify: true }))
      // Profili caricati (o errore già segnalato): il ripristino della sessione li aspetta.
      .finally(() => configStore.patch({ profilesReady: true }));
  }, []);

  useEffect(() => {
    api
      .listWorkspaces()
      .then((list) => workspacesStore.loaded(list))
      .catch((e) => workspacesStore.failed(String(e)));
  }, []);

  // Avvio predefinito globale: una volta (gli avvii integrati li legge `useLaunchesSync`).
  // Senza di lui l'app userebbe i valori di default: l'utente va avvisato.
  useEffect(() => {
    api
      .getLaunchSettings()
      .then((s) => configStore.patch({ globalLaunch: s.default_launch, showUsage: s.show_usage }))
      .catch((e) => report("caricamento delle impostazioni degli avvii", e, { notify: true }));
  }, []);

  // Headroom: interruttore e porta (la dashboard sta nel piede della sidebar).
  useEffect(() => {
    void loadHeadroomSettings();
  }, []);

  // Suoni di notifica personalizzati: pronti prima della prima notifica.
  useEffect(() => {
    void loadNotifySounds();
  }, []);

  // Dettatura: se qui funziona e cosa è installato (il microfono del composer).
  useEffect(refreshDictationStatus, []);

  // Conversazione a voce: se qui funziona e come si avvia.
  useEffect(refreshVoiceStatus, []);

  // Versione dell'app (footer della sidebar).
  useEffect(() => {
    getVersion()
      .then((appVersion) => configStore.patch({ appVersion }))
      .catch(ignoreError("la versione è solo un'etichetta nel footer; fuori da Tauri non esiste"));
  }, []);
}
