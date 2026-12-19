// Installazione e impostazioni della conversazione a voce. Il download parte solo da `installVoice`, chiamata dal dialogo
// che ne mostra dimensione, origine e licenze.

import { Channel } from "@tauri-apps/api/core";
import type { InstallProgress } from "../../bindings/InstallProgress";
import type { VoiceSettings } from "../../bindings/VoiceSettings";
import { errorMessage, report } from "../../lib/errors";
import { noticeStore } from "../../lib/notices";
import { api } from "../../lib/tauri";
import { PREVIEW_TEXT, VOICE_READY } from "../../lib/voiceStatus";
import { voiceStore } from "../../stores/voice";
import { createPlayer } from "../voice/player";
import { trackSave } from "./settingsSave";
import { refreshVoiceStatus } from "./voice";

/** Chiave di coda dei salvataggi della voce. */
const VOICE_SAVE_KEY = "voice";

export const openVoiceInstall = (): void => voiceStore.setInstallOpen(true);
/** Chiude il dialogo; un download in corso continua e si ritrova riaprendolo. */
export const closeVoiceInstall = (): void => voiceStore.setInstallOpen(false);

export async function installVoice(): Promise<void> {
  if (voiceStore.getState().install) return;
  voiceStore.installStarted();
  const channel = new Channel<InstallProgress>();
  channel.onmessage = voiceStore.installAdvanced;
  try {
    const installed = await api.voiceInstall(channel);
    if (installed) {
      voiceStore.statusLoaded(installed);
      // Con il dialogo aperto lo dice lui.
      if (!voiceStore.getState().installOpen) {
        noticeStore.push({ key: "voice:installed", level: "success", text: VOICE_READY });
      }
    }
    voiceStore.installEnded(null);
  } catch (e) {
    report("installazione della voce", e, { notify: !voiceStore.getState().installOpen });
    voiceStore.installEnded(errorMessage(e));
    refreshVoiceStatus();
  }
}

/** Annulla il download in corso: il backend elimina i file parziali. */
export function cancelVoiceInstall(): void {
  api.voiceInstallCancel().catch((e) => report("annullamento dell'installazione della voce", e, { notify: true }));
}

export function changeVoiceSettings(patch: Partial<VoiceSettings>): Promise<boolean> {
  return trackSave(
    "salvataggio della voce",
    async () => {
      const current = voiceStore.getState().status?.settings;
      if (!current) throw new Error("impostazioni della voce non ancora lette");
      voiceStore.statusLoaded(await api.voiceSettingsSet({ ...current, ...patch }));
    },
    VOICE_SAVE_KEY,
  );
}

/** Libera lo spazio dei componenti. */
export function removeVoice(): Promise<boolean> {
  return trackSave(
    "rimozione dei componenti della voce",
    async () => voiceStore.statusLoaded(await api.voiceRemove()),
    VOICE_SAVE_KEY,
  );
}

/** Fa sentire la voce scelta. */
export async function previewVoice(): Promise<void> {
  const player = createPlayer();
  try {
    const clip = await player.clip(await api.voiceSpeak(PREVIEW_TEXT));
    await clip.play(() => undefined);
  } catch (e) {
    report("anteprima della voce", e, { notify: true });
  } finally {
    player.close();
  }
}
