import { replyChatPermission } from "../../app/actions/chat";
import { canAnswerPermission, permissionLabel, permissionStateLabel } from "../../lib/chatFormat";
import type { ChatFeatures, ChatItem, PermissionDecision } from "../../lib/tauri";
import { Button } from "../ui/button";

type PermissionItem = Extract<ChatItem, { kind: "permission" }>;

const DECISION_VARIANT: Record<PermissionDecision, "default" | "outline" | "ghost"> = {
  once: "default",
  always: "outline",
  reject: "ghost",
};

/** Le scelte nell'ordine del prototipo: consenti, consenti sempre, nega. */
const ORDER: PermissionDecision[] = ["once", "always", "reject"];

interface Props {
  tabId: string;
  item: PermissionItem;
  features: ChatFeatures | null;
  /** Porta al terminale (permesso a cui si risponde solo li'). */
  onOpenTerminal?: () => void;
}

/** Scheda ambra di una richiesta di permesso: risposta dalla chat solo se l'integrazione lo permette. */
export default function ChatPermissionCard({ tabId, item, features, onOpenTerminal }: Props) {
  const answerable = canAnswerPermission(item, features);
  const outcome = permissionStateLabel(item.state);
  const options = ORDER.filter((d) => item.options.includes(d));
  return (
    <div
      role={outcome ? undefined : "alert"}
      className="flex flex-col gap-2.5 rounded-xl border border-status-attention/45 bg-base px-3.5 py-[13px]"
    >
      <span className="text-[11px] font-medium uppercase tracking-[0.07em] text-status-attention">
        Permesso richiesto
      </span>
      <div>
        Vuole usare <code className="rounded bg-surface-2 px-[5px] py-px font-mono text-xs">{item.tool}</code>
        {item.summary && <span className="whitespace-pre-wrap break-words text-text-secondary"> · {item.summary}</span>}
      </div>
      {item.resources.length > 0 && (
        <pre className="m-0 overflow-x-auto rounded-lg bg-background px-2.5 py-2 font-mono text-[11.5px] leading-relaxed">
          {item.resources.join("\n")}
        </pre>
      )}
      {outcome ? (
        <p className="text-xs text-muted-foreground">{outcome}</p>
      ) : (
        <div className="flex flex-wrap items-center gap-1.5">
          {options.map((decision) => (
            <Button
              key={decision}
              size="sm"
              variant={DECISION_VARIANT[decision]}
              disabled={!answerable}
              title={answerable ? undefined : "Questo permesso si risponde nel terminale"}
              onClick={() => replyChatPermission(tabId, item.id, decision)}
            >
              {permissionLabel(decision)}
            </Button>
          ))}
          {!answerable && onOpenTerminal && (
            <Button size="sm" variant="ghost" onClick={onOpenTerminal}>
              Rispondi nel terminale
            </Button>
          )}
        </div>
      )}
    </div>
  );
}
