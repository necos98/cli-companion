import { useEffect } from "react";
import { Check, Copy, ExternalLink } from "lucide-react";
import {
  cancelTelegramPairing,
  confirmTelegramPairing,
  refreshTelegram,
  startTelegramPairing,
} from "../../../app/actions/telegram";
import { useCopyToClipboard } from "../../../hooks/useCopyToClipboard";
import { openExternal } from "../../../lib/openExternal";
import { PAIRING_END_TEXTS, accountLabel, msToExpiry, pairingLink } from "../../../lib/telegram";
import type { TelegramAccount } from "../../../bindings/TelegramAccount";
import type { TelegramPairing } from "../../../bindings/TelegramPairing";
import type { TelegramPairingEnd } from "../../../bindings/TelegramPairingEnd";
import { Button } from "../../ui/button";
import { SettingRow } from "../shared";

const TIME = new Intl.DateTimeFormat("it-IT", { hour: "2-digit", minute: "2-digit" });

/** Alla scadenza il backend non manda eventi: si rilegge lo stato. */
function useExpiryRefresh(pairing: TelegramPairing | null) {
  useEffect(() => {
    if (!pairing) return;
    const timer = window.setTimeout(refreshTelegram, msToExpiry(pairing, Date.now()));
    return () => window.clearTimeout(timer);
  }, [pairing]);
}

function WaitingForCode({ bot, pairing }: { bot: string; pairing: Extract<TelegramPairing, { step: "waiting" }> }) {
  const { copied, copy } = useCopyToClipboard("codice di abbinamento");
  return (
    <SettingRow
      stack
      title="Scrivi questo codice al bot"
      help={`Apri la chat con @${bot} e premi Avvia, oppure scrivi il codice a mano. Vale fino alle ${TIME.format(pairing.expires_at)}, una volta sola.`}
    >
      <output aria-label="Codice di abbinamento" className="select-all font-mono text-2xl tracking-[0.2em]">
        {pairing.code}
      </output>
      <p role="status" className="text-[12px] text-muted-foreground">
        In attesa del codice… Tentativi rimasti: {pairing.attempts_left}.
      </p>
      <div className="flex flex-wrap gap-2">
        <Button size="sm" onClick={() => openExternal(pairingLink(bot, pairing.code))}>
          <ExternalLink />
          Apri la chat
        </Button>
        <Button size="sm" variant="outline" onClick={() => copy(pairing.code)}>
          {copied ? <Check /> : <Copy />}
          {copied ? "Copiato" : "Copia il codice"}
        </Button>
        <Button size="sm" variant="outline" onClick={() => void cancelTelegramPairing()}>
          Annulla
        </Button>
      </div>
    </SettingRow>
  );
}

function ConfirmAccount({ account }: { account: TelegramAccount }) {
  return (
    <SettingRow
      stack
      title="Sei tu?"
      help="Questo account ha scritto il codice. Confermando potrà ricevere gli avvisi e leggere lo stato delle code."
    >
      <p role="status" className="break-words text-[13px] font-medium">
        {accountLabel(account)}
      </p>
      <div className="flex flex-wrap gap-2">
        <Button size="sm" onClick={() => void confirmTelegramPairing(account.user_id)}>
          Sì, collega questo account
        </Button>
        <Button size="sm" variant="outline" onClick={() => void cancelTelegramPairing()}>
          Non sono io
        </Button>
      </div>
    </SettingRow>
  );
}

interface Props {
  bot: string;
  pairing: TelegramPairing | null;
  ended: TelegramPairingEnd | null;
}

/** Abbinamento dell'account: codice, attesa e conferma di chi l'ha scritto. */
export default function PairingSection({ bot, pairing, ended }: Props) {
  useExpiryRefresh(pairing);

  if (pairing?.step === "waiting") return <WaitingForCode bot={bot} pairing={pairing} />;
  if (pairing?.step === "claimed") return <ConfirmAccount account={pairing.account} />;
  return (
    <SettingRow
      title="Abbina il tuo account"
      help={ended ? PAIRING_END_TEXTS[ended] : "Finché non lo abbini, il bot non risponde a nessuno."}
    >
      <Button size="sm" onClick={() => void startTelegramPairing()}>
        Crea un codice
      </Button>
    </SettingRow>
  );
}
