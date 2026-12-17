import { memo, useState } from "react";
import { focusTerminal, setInboxFilter } from "../../app/actions/view";
import { focusChatProposal } from "../../app/actions/chatProposals";
import { useInbox } from "../../hooks/useInbox";
import { useStore } from "../../hooks/useStore";
import { filterInbox, inboxAgo, inboxCountByWorkspace } from "../../lib/inbox";
import type { InboxItem } from "../../lib/inbox";
import type { Workspace } from "../../lib/tauri";
import { cn } from "../../lib/utils";
import { navStore } from "../../stores/nav";
import { tabsStore } from "../../stores/tabs";
import { visibleWorkspaces, workspacesStore } from "../../stores/workspaces";
import StatusDot from "../StatusDot";
import { usePanelNow } from "../tasks/usePanelNow";
import InboxCardBody, { BTN_SECONDARY, goTo } from "./InboxCardBody";

const CHIP =
  "h-[26px] rounded-full border px-2.5 text-[12px] transition-colors focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring";

interface CardProps {
  item: InboxItem;
  workspace: Workspace;
  open: boolean;
  onToggle: () => void;
  now: number;
}

/** Una voce: tipo, titolo, workspace · sottotitolo · da quanto; aperta, ciò che serve per decidere. */
function InboxCard({ item, workspace, open, onToggle, now }: CardProps) {
  const ago = inboxAgo(item.at, now);
  const proposal = "proposal" in item.source ? item.source.proposal : undefined;
  const sourceTab = proposal?.source_tab;
  const sourceOpen = useStore(tabsStore, (tabs) => !!sourceTab && tabs.some((tab) => tab.key === sourceTab));
  // Chi porta altrove (sessione, task) ha l'azione già sulla riga; Rivedi e Riprova aprono la voce.
  const direct = item.action === "open-session" || item.action === "open-task";
  return (
    <article
      aria-label={`${item.label}: ${item.title}`}
      className={cn("rounded-[10px] border bg-base", open && "border-border-strong bg-surface")}
    >
      <div className="flex items-center gap-3 px-3.5 py-3">
        <button
          type="button"
          onClick={onToggle}
          aria-expanded={open}
          className="grid min-w-0 flex-1 grid-cols-[auto_minmax(0,1fr)] items-center gap-3 text-left focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring max-[860px]:grid-cols-1"
        >
          <span
            className={cn(
              "flex min-w-[96px] items-center gap-[7px] text-[11.5px]",
              item.tone === "err" ? "text-destructive" : "text-status-attention",
            )}
          >
            <StatusDot tone={item.tone} label={item.label} />
            {item.label}
          </span>
          <span className="min-w-0">
            <b className="block truncate font-[450]">{item.title}</b>
            <small className="block truncate text-[11.5px] text-faint">
              {[workspace.name, item.subtitle, ago].filter(Boolean).join(" · ")}
            </small>
          </span>
        </button>
        {!open && (
          <button
            type="button"
            onClick={direct ? () => goTo(item) : onToggle}
            className={`${BTN_SECONDARY} h-6 flex-shrink-0 px-2 text-[12px]`}
          >
            {item.actionLabel}
          </button>
        )}
      </div>
      {open && (
        <div className="flex flex-col gap-3 px-3.5 pb-3.5 pl-[124px] max-[860px]:pl-3.5">
          <InboxCardBody item={item} workspace={workspace} />
          {proposal && sourceTab && sourceOpen && (
            <button
              type="button"
              className={`${BTN_SECONDARY} self-start`}
              onClick={() => {
                if (!focusChatProposal(sourceTab, proposal.id)) focusTerminal(sourceTab);
              }}
            >
              Vai alla sessione d’origine
            </button>
          )}
        </div>
      )}
    </article>
  );
}

/**
 * "In attesa di te": domande, permessi, proposte e fallimenti di tutti i workspace in un solo posto, con i
 * filtri per workspace. Le proposte si decidono qui; alle domande dei worker si risponde nella loro sessione.
 */
function InboxView() {
  const items = useInbox();
  const workspaces = useStore(workspacesStore, visibleWorkspaces);
  const filter = useStore(navStore, (s) => s.inboxFilter);
  const [openId, setOpenId] = useState<string | null>(null);
  const now = usePanelNow(true);

  const counts = inboxCountByWorkspace(items);
  const shown = filterInbox(items, filter !== null && counts[filter] ? filter : null);
  const byId = new Map(workspaces.map((w) => [w.id, w]));

  return (
    <div className="mx-auto flex max-w-[960px] flex-col gap-5 px-6 pb-10 pt-7">
      <div>
        <h1 className="m-0 text-[22px] font-semibold tracking-tight">In attesa di te</h1>
        <p className="mt-1 text-[13px] text-faint">
          Domande, permessi, proposte e fallimenti di tutti i workspace, in un solo posto.
        </p>
      </div>

      {items.length > 0 && (
        <div role="group" aria-label="Filtra per workspace" className="flex flex-wrap gap-1.5">
          <button
            type="button"
            aria-pressed={shown === items}
            onClick={() => setInboxFilter(null)}
            className={cn(
              CHIP,
              shown === items ? "border-border-strong bg-surface-2 text-foreground" : "text-text-secondary",
            )}
          >
            Tutti · {items.length}
          </button>
          {workspaces.map((w) =>
            counts[w.id] ? (
              <button
                key={w.id}
                type="button"
                aria-pressed={filter === w.id}
                onClick={() => setInboxFilter(w.id)}
                className={cn(
                  CHIP,
                  filter === w.id ? "border-border-strong bg-surface-2 text-foreground" : "text-text-secondary",
                )}
              >
                {w.name} · {counts[w.id]}
              </button>
            ) : null,
          )}
        </div>
      )}

      {shown.length === 0 ? (
        <div className="grid place-items-center py-16 text-center text-faint">
          <div>
            <b className="mb-1 block text-[14px] font-medium text-foreground">Niente da decidere</b>
            Quando un agente ha bisogno di te, lo trovi qui.
          </div>
        </div>
      ) : (
        <div className="flex flex-col gap-2">
          {shown.map((item) => {
            const ws = byId.get(item.workspaceId);
            return ws ? (
              <InboxCard
                key={item.id}
                item={item}
                workspace={ws}
                open={openId === item.id}
                onToggle={() => setOpenId((cur) => (cur === item.id ? null : item.id))}
                now={now}
              />
            ) : null;
          })}
        </div>
      )}
    </div>
  );
}

export default memo(InboxView);
