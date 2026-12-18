import { useState } from "react";
import { Send } from "lucide-react";
import { changeTelegramAlerts, sendTelegramTest } from "../../../app/actions/telegram";
import { ALERT_TEXTS, accountLabel } from "../../../lib/telegram";
import type { TelegramAccount } from "../../../bindings/TelegramAccount";
import type { TelegramAlerts } from "../../../bindings/TelegramAlerts";
import { Button } from "../../ui/button";
import { Switch } from "../../ui/switch";
import { SettingRow, SettingsGroup } from "../shared";

type TestOutcome = { kind: "idle" } | { kind: "sending" } | { kind: "sent" } | { kind: "failed"; error: string };

function TestMessageRow() {
  const [outcome, setOutcome] = useState<TestOutcome>({ kind: "idle" });

  const send = async () => {
    setOutcome({ kind: "sending" });
    const error = await sendTelegramTest();
    setOutcome(error === null ? { kind: "sent" } : { kind: "failed", error });
  };

  return (
    <SettingRow
      title="Messaggio di prova"
      help={
        <span role="status">
          {outcome.kind === "sent" && "Inviato: controlla la chat con il bot."}
          {outcome.kind === "failed" && <span className="text-destructive">{outcome.error}</span>}
        </span>
      }
    >
      <Button size="sm" variant="outline" disabled={outcome.kind === "sending"} onClick={() => void send()}>
        <Send />
        {outcome.kind === "sending" ? "Invio in corso…" : "Invia"}
      </Button>
    </SettingRow>
  );
}

const ALERTS = Object.keys(ALERT_TEXTS) as (keyof TelegramAlerts)[];

/** L'account collegato, il messaggio di prova e gli avvisi da ricevere. */
export default function LinkedAccount({ account, alerts }: { account: TelegramAccount; alerts: TelegramAlerts }) {
  return (
    <>
      <SettingRow title="Account collegato" help={accountLabel(account)} />
      <TestMessageRow />
      <SettingsGroup>Avvisi</SettingsGroup>
      <p className="max-w-[58ch] text-[12px] text-muted-foreground">
        Riguardano i task delle code, in tutti i workspace. Arrivano anche con la finestra ridotta a icona.
      </p>
      {ALERTS.map((id) => (
        <SettingRow key={id} title={ALERT_TEXTS[id].title} help={ALERT_TEXTS[id].help}>
          <Switch
            checked={alerts[id]}
            label={`Avviso: ${ALERT_TEXTS[id].title}`}
            onCheckedChange={(on) => void changeTelegramAlerts({ [id]: on })}
          />
        </SettingRow>
      ))}
    </>
  );
}
