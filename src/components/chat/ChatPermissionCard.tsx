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

interface Props {
  tabId: string;
  item: PermissionItem;
  features: ChatFeatures | null;
}

/** Richiesta di permesso dell'agente: risposta dalla chat solo se l'integrazione lo permette. */
export default function ChatPermissionCard({ tabId, item, features }: Props) {
  const answerable = canAnswerPermission(item, features);
  const outcome = permissionStateLabel(item.state);
  return (
    <div className="flex max-w-[92%] flex-col gap-2 rounded-lg border border-status-attention/50 bg-status-attention/10 px-3 py-2.5 text-sm">
      <p className="font-medium text-status-attention">Permesso richiesto · {item.tool}</p>
      <p>{item.summary}</p>
      {item.resources.length > 0 && (
        <ul className="flex flex-col gap-0.5 font-mono text-xs text-muted-foreground">
          {item.resources.map((resource, i) => (
            <li key={i} className="break-all">
              {resource}
            </li>
          ))}
        </ul>
      )}
      {outcome ? (
        <p className="text-xs text-muted-foreground">{outcome}</p>
      ) : (
        <div className="flex flex-wrap items-center gap-2">
          {item.options.map((decision) => (
            <Button
              key={decision}
              size="sm"
              variant={DECISION_VARIANT[decision]}
              disabled={!answerable}
              onClick={() => replyChatPermission(tabId, item.id, decision)}
            >
              {permissionLabel(decision)}
            </Button>
          ))}
          {!answerable && <span className="text-[11px] text-faint">Rispondi nel terminale</span>}
        </div>
      )}
    </div>
  );
}
