import { useEffect } from "react";
import { disconnectTelegram, refreshTelegram } from "../../app/actions/telegram";
import { useStore } from "../../hooks/useStore";
import { useTauriEvent } from "../../hooks/useTauriEvent";
import { HEALTH_TEXTS, needsToken } from "../../lib/telegram";
import type { TelegramStatus } from "../../bindings/TelegramStatus";
import { telegramStore } from "../../stores/telegram";
import { Button } from "../ui/button";
import ConfirmButton from "./bots/ConfirmButton";
import { SettingRow, SettingsGroup } from "./shared";
import LinkedAccount from "./telegram/LinkedAccount";
import PairingSection from "./telegram/PairingSection";
import SetupGuide from "./telegram/SetupGuide";
import TokenForm from "./telegram/TokenForm";

function ConnectionRow({ status }: { status: TelegramStatus }) {
  const { label, tone, help } = HEALTH_TEXTS[status.health];
  return (
    <SettingRow title={`Bot @${status.bot}`} help={help}>
      <span role="status" className="flex items-center gap-2 text-[12px]">
        <span aria-hidden="true" className="status-dot" data-tone={tone} />
        {label}
      </span>
    </SettingRow>
  );
}

function ConnectedBot({ status, bot }: { status: TelegramStatus; bot: string }) {
  return (
    <>
      <SettingsGroup>Collegamento</SettingsGroup>
      <ConnectionRow status={status} />
      {needsToken(status) && (
        <SettingRow stack title="Nuovo token" help="Con un token dello stesso bot l'account resta abbinato.">
          <TokenForm />
        </SettingRow>
      )}
      {status.blocked && (
        <p role="alert" className="py-2 text-[12px] text-status-attention">
          Hai bloccato il bot su Telegram: i messaggi non arrivano. Sbloccalo dalla chat.
        </p>
      )}
      {status.account ? (
        <LinkedAccount
          account={status.account}
          alerts={status.alerts}
          remotePermissions={status.remote_permissions}
          remoteChat={status.remote_chat}
        />
      ) : (
        !needsToken(status) && <PairingSection bot={bot} pairing={status.pairing} ended={status.pairing_ended} />
      )}
      <SettingsGroup>Scollega</SettingsGroup>
      <SettingRow
        title="Scollega Telegram"
        help="Elimina il token dal portachiavi e dimentica l'account. Il bot resta tuo: per eliminarlo usa BotFather."
      >
        <ConfirmButton
          label="Scollega…"
          question="Scollegare il bot?"
          confirmLabel="Scollega"
          disabled={false}
          destructive
          onConfirm={() => void disconnectTelegram()}
        />
      </SettingRow>
    </>
  );
}

/** App › Telegram: guida, abbinamento, stato, avvisi, permessi e chat del bot personale. */
export default function TelegramPage() {
  const { status, loadError } = useStore(telegramStore, (s) => s);

  useEffect(refreshTelegram, []);
  useTauriEvent("telegram-status", telegramStore.statusReceived);

  return (
    <>
      <p className="max-w-[62ch] text-[12px] text-muted-foreground">
        Funziona solo mentre cli-companion è aperto e il PC è acceso. I messaggi passano dai server di Telegram e non
        sono cifrati end-to-end: contengono nomi dei workspace, titoli dei task, domande dei worker, il testo delle
        proposte quando apri il dettaglio e, se accendi la chat, i messaggi e le risposte degli agenti.
      </p>
      {!status && !loadError && (
        <p role="status" className="mt-4 text-[12px] text-muted-foreground">
          Lettura del collegamento…
        </p>
      )}
      {!status && loadError && (
        <div role="alert" className="mt-4 flex flex-wrap items-center gap-2 text-[12px] text-destructive">
          {loadError}
          <Button size="sm" variant="outline" onClick={refreshTelegram}>
            Riprova
          </Button>
        </div>
      )}
      {status && (status.bot === null ? <SetupGuide /> : <ConnectedBot status={status} bot={status.bot} />)}
    </>
  );
}
