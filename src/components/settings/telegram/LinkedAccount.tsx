import { useState } from "react";
import { Send } from "lucide-react";
import {
  changeTelegramAlerts,
  changeTelegramChat,
  changeTelegramPermissions,
  sendTelegramTest,
} from "../../../app/actions/telegram";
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

const PERMISSIONS_TITLE = "Consenti e nega da Telegram";
const PERMISSIONS_WARNING_ID = "telegram-permissions-warning";

/** L'interruttore dei permessi: spento di fabbrica, con il suo rischio sempre in vista. */
function RemotePermissions({ enabled }: { enabled: boolean }) {
  return (
    <>
      <SettingsGroup>Permessi degli agenti</SettingsGroup>
      <p id={PERMISSIONS_WARNING_ID} className="max-w-[58ch] text-[12px] text-status-attention">
        Attenzione: con questo interruttore acceso, chi controlla il tuo account Telegram può autorizzare comandi su
        questo PC. Proteggi l'account con la verifica in due passaggi.
      </p>
      <SettingRow
        title={PERMISSIONS_TITLE}
        help="Quando la finestra non è in primo piano, la richiesta arriva su Telegram con il comando da eseguire. Si consente solo una volta, mai per sempre; senza risposta passa al terminale."
      >
        <Switch
          checked={enabled}
          label={PERMISSIONS_TITLE}
          describedBy={PERMISSIONS_WARNING_ID}
          onCheckedChange={(on) => void changeTelegramPermissions(on)}
        />
      </SettingRow>
    </>
  );
}

const CHAT_TITLE = "Scrivi alle sessioni da Telegram";
const CHAT_WARNING_ID = "telegram-chat-warning";

/** L'interruttore della chat con le sessioni: spento di fabbrica, con il suo rischio sempre in vista. */
function RemoteChat({ enabled }: { enabled: boolean }) {
  return (
    <>
      <SettingsGroup>Chat con le sessioni aperte</SettingsGroup>
      <p id={CHAT_WARNING_ID} className="max-w-[58ch] text-[12px] text-status-attention">
        Attenzione: con questo interruttore acceso, i messaggi che scrivi al bot comandano un agente su questo PC, e le
        sue risposte, che possono citare codice e file, passano dai server di Telegram.
      </p>
      <SettingRow
        title={CHAT_TITLE}
        help="Con /sessioni scegli una sessione già aperta: le arrivano i tuoi messaggi e ricevi la risposta finale. /ferma interrompe l'agente, /esci lascia la sessione; dopo 30 minuti senza uso va scelta di nuovo."
      >
        <Switch
          checked={enabled}
          label={CHAT_TITLE}
          describedBy={CHAT_WARNING_ID}
          onCheckedChange={(on) => void changeTelegramChat(on)}
        />
      </SettingRow>
    </>
  );
}

interface LinkedAccountProps {
  account: TelegramAccount;
  alerts: TelegramAlerts;
  remotePermissions: boolean;
  remoteChat: boolean;
}

/** L'account collegato, il messaggio di prova, gli avvisi da ricevere, i permessi e la chat. */
export default function LinkedAccount({ account, alerts, remotePermissions, remoteChat }: LinkedAccountProps) {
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
      <RemotePermissions enabled={remotePermissions} />
      <RemoteChat enabled={remoteChat} />
    </>
  );
}
