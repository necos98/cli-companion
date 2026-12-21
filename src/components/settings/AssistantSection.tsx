import { useEffect } from "react";
import { enableAssistant, refreshAssistant } from "../../app/actions/assistant";
import { useStore } from "../../hooks/useStore";
import { assistantStore } from "../../stores/assistant";
import { Switch } from "../ui/switch";
import { SettingRow } from "./shared";

/** App › Generale: il consenso all'assistente, per darlo o revocarlo. */
export default function AssistantSection() {
  const view = useStore(assistantStore, (s) => s.view);

  useEffect(refreshAssistant, []);

  if (!view) return null;
  return (
    <SettingRow
      title="Assistente"
      help={
        view.agent === null
          ? "Serve un agente attivo che sappia fare da assistente."
          : `Risponde e comanda l'app dal pannello Assistente (Ctrl+Maiusc+A). Le domande e ciò che legge per rispondere vanno al servizio di ${view.agent}, o a quello del modello scelto lì, e ne consumano il piano. Spegnendolo la conversazione si cancella.`
      }
    >
      <Switch
        checked={view.enabled}
        onCheckedChange={(enabled) => void enableAssistant(enabled)}
        label="Assistente"
        disabled={view.agent === null && !view.enabled}
      />
    </SettingRow>
  );
}
