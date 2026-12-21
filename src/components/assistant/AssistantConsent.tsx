import { useState } from "react";
import { enableAssistant } from "../../app/actions/assistant";
import { openAgentSettings } from "../../app/actions/settings";
import { Button } from "../ui/button";

/** Prima di usarlo: cosa fa, cosa esce da questo PC e cosa consuma. Senza un sì non parte nulla. */
export default function AssistantConsent({ agent }: { agent: string | null }) {
  const [saving, setSaving] = useState(false);

  if (agent === null) {
    return (
      <div className="flex flex-col items-start gap-3 p-4 text-[13px] leading-relaxed text-text-secondary">
        <p>Nessun agente attivo sa fare da assistente. Attivane uno che lo sa fare fra gli agenti.</p>
        <Button size="sm" variant="outline" onClick={openAgentSettings}>
          Apri Agenti
        </Button>
      </div>
    );
  }

  const enable = () => {
    setSaving(true);
    void enableAssistant(true).finally(() => setSaving(false));
  };

  return (
    <div className="flex flex-col items-start gap-3 overflow-y-auto p-4 text-[13px] leading-relaxed text-text-secondary">
      <p className="text-foreground">
        Chiedi con parole tue cosa succede nei tuoi progetti, o cosa fare: aprire una pagina, scrivere a una sessione,
        mettere in pausa una coda.
      </p>
      <p>Prima di attivarlo:</p>
      <ul className="flex list-disc flex-col gap-2 pl-4">
        <li>
          Le tue domande e ciò che l'assistente legge per risponderti (nomi dei progetti, task, ultime risposte delle
          sessioni) vanno al servizio di {agent}, o a quello del modello che hai scelto lì.
        </li>
        <li>
          Usa il tuo accesso a {agent} e ne consuma il piano, come una sessione. Se cambi agente predefinito, te lo
          richiede.
        </li>
        <li>Non può eseguire comandi né leggere file. Ciò che tocca un agente parte solo se lo confermi.</li>
        <li>La conversazione resta in memoria e si perde chiudendo l'app.</li>
      </ul>
      <Button size="sm" disabled={saving} onClick={enable}>
        Attiva l'assistente
      </Button>
      <p className="text-[12px] text-faint">Si spegne da Impostazioni › Generale.</p>
    </div>
  );
}
