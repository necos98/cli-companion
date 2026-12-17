import { useEffect } from "react";
import { setCompletionNotification } from "../../app/actions/notifySounds";
import { cancelRecording } from "../../app/actions/soundRecording";
import { MAX_SOUND_SECONDS } from "../../lib/soundClip";
import { useStore } from "../../hooks/useStore";
import { NOTIFY_SOUND_KINDS, notifySoundsStore } from "../../stores/notifySounds";
import NotifySoundRow from "./NotifySoundRow";
import { SettingRow, SettingsGroup } from "./shared";
import { Switch } from "../ui/switch";
import type { CompletionNotifications } from "../../bindings/CompletionNotifications";

const NOTIFICATION_LABELS: Record<keyof CompletionNotifications, string> = {
  group: "Gruppo di task completato",
  goal: "Task dell’obiettivo completati",
  milestone: "Task della milestone completati",
  sound: "Riproduci il suono di completamento",
};

/** App › Generale › Suoni. */
export default function NotifySoundsSection() {
  const loadError = useStore(notifySoundsStore, (s) => s.loadError);
  const loaded = useStore(notifySoundsStore, (s) => s.loaded);
  const notifications = useStore(notifySoundsStore, (s) => s.sounds.completion_notifications);

  // Lasciando la pagina (o chiudendo le Impostazioni) una registrazione in corso si annulla e il microfono si rilascia.
  useEffect(() => cancelRecording, []);

  return (
    <>
      <SettingsGroup>Suoni</SettingsGroup>
      <p className="max-w-[58ch] text-[12px] text-muted-foreground">
        Un file audio (WAV, MP3, OGG, M4A) si usa appena lo scegli; una registrazione dal microfono la ascolti e poi la
        confermi. Al massimo {MAX_SOUND_SECONDS} secondi.
      </p>
      {loadError && <p className="mt-1 text-xs text-destructive">Suoni personalizzati non letti: {loadError}</p>}
      {NOTIFY_SOUND_KINDS.map((kind) => (
        <NotifySoundRow key={kind} kind={kind} />
      ))}
      <SettingsGroup>Notifiche di completamento</SettingsGroup>
      {(Object.keys(NOTIFICATION_LABELS) as Array<keyof CompletionNotifications>).map((kind) => (
        <SettingRow key={kind} title={NOTIFICATION_LABELS[kind]}>
          <Switch
            checked={notifications[kind]}
            disabled={!loaded}
            label={NOTIFICATION_LABELS[kind]}
            onCheckedChange={(enabled) => void setCompletionNotification(kind, enabled)}
          />
        </SettingRow>
      ))}
    </>
  );
}
