import { ExternalLink } from "lucide-react";
import { BOTFATHER_URL } from "../../../lib/telegram";
import { openExternal } from "../../../lib/openExternal";
import { Button } from "../../ui/button";
import TokenForm from "./TokenForm";

/** I passi per creare un bot personale e collegarlo. */
export default function SetupGuide() {
  return (
    <ol className="mt-4 flex max-w-[62ch] list-decimal flex-col gap-3 pl-5 text-[13px] marker:text-faint">
      <li>
        <p>Apri BotFather, il bot ufficiale di Telegram che crea gli altri bot.</p>
        <Button size="sm" variant="outline" className="mt-1.5" onClick={() => openExternal(BOTFATHER_URL)}>
          <ExternalLink />
          Apri BotFather
        </Button>
      </li>
      <li>
        Mandagli <code>/newbot</code>, poi scegli un nome e un nome utente che finisce con <code>bot</code>. Crea un bot
        nuovo solo per cli-companion: uno già usato da un altro programma non funziona.
      </li>
      <li>
        <p className="mb-1.5">Copia il token che ti risponde e incollalo qui.</p>
        <TokenForm />
      </li>
      <li className="text-muted-foreground">
        Poi abbini il tuo account: il bot risponderà solo a te, gli altri vengono ignorati.
      </li>
    </ol>
  );
}
