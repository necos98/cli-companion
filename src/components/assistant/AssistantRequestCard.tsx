import { cancelRequest, confirmRequest } from "../../app/actions/assistant";
import { requestOutcome } from "../../lib/assistant";
import type { AssistantItem } from "../../bindings/AssistantItem";
import { cn } from "../../lib/utils";
import { Button } from "../ui/button";

type RequestItem = Extract<AssistantItem, { kind: "request" }>;

const CONTENT = "max-h-60 overflow-y-auto whitespace-pre-wrap break-words rounded-lg bg-background px-2.5 py-2";

const clock = (at: number) => new Date(at).toLocaleTimeString("it-IT", { hour: "2-digit", minute: "2-digit" });

/**
 * Una richiesta dell'assistente: a chi e cosa, parola per parola. Parte solo con "Conferma"; i bottoni ci sono una
 * volta sola, poi resta l'esito.
 */
export default function AssistantRequestCard({ item }: { item: RequestItem }) {
  const { title, recipient, context, content } = item.request;
  const outcome = requestOutcome(item);
  return (
    <section
      aria-label={`${title}: ${recipient}`}
      className={cn(
        "flex flex-col gap-2 rounded-xl border px-3.5 py-3 text-[12.5px]",
        outcome === null && "border-status-attention/45",
      )}
    >
      <span
        className={cn(
          "text-[11px] font-medium uppercase tracking-[0.07em]",
          outcome === null ? "text-status-attention" : "text-faint",
        )}
      >
        {outcome === null ? "Da confermare" : "Richiesta"}
      </span>
      <p className="break-words">
        {title} · <b className="font-medium">{recipient}</b>
      </p>
      {context !== null && <p className={cn(CONTENT, "text-text-secondary")}>{context}</p>}
      {content !== null && <p className={CONTENT}>{content}</p>}
      {outcome === null && (
        <div className="flex flex-wrap items-center gap-1.5">
          <Button size="sm" onClick={() => confirmRequest(item.id)}>
            Conferma
          </Button>
          <Button size="sm" variant="ghost" onClick={() => cancelRequest(item.id)}>
            Annulla
          </Button>
          <span className="ml-auto text-[11px] text-faint">Scade alle {clock(item.expires_at)}</span>
        </div>
      )}
      {/* C'è anche da vuoto: un lettore di schermo annuncia l'esito solo se l'elemento esisteva già. */}
      <p
        role="status"
        className={cn(
          "text-xs",
          outcome === null && "sr-only",
          item.state === "failed" ? "text-destructive" : "text-muted-foreground",
        )}
      >
        {outcome}
      </p>
    </section>
  );
}
