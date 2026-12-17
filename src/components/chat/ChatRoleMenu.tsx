import { Check, ChevronDown, ContactRound, Settings } from "lucide-react";
import { useState } from "react";
import { useStore } from "../../hooks/useStore";
import { configStore, botLaunchesFor } from "../../stores/config";
import { tabsStore, findTab } from "../../stores/tabs";
import { workspaceById, workspacesStore } from "../../stores/workspaces";
import { uiStore } from "../../stores/ui";
import { launchBotId } from "../../lib/botLaunch";
import { chatAvailable } from "../../lib/chat";
import { launchBlockReason } from "../../lib/launchMenu";
import { workspaceEnvKey } from "../../lib/usage";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from "../ui/dropdown-menu";

export function useChatRole(tabId: string) {
  const botId = useStore(tabsStore, (s) => launchBotId(findTab(s, tabId)?.launchId));
  return useStore(configStore, (s) => s.botSettings.agents.find((b) => b.id === botId));
}

export default function ChatRoleMenu({
  tabId,
  disabled,
  onChange,
  className,
}: {
  tabId: string;
  disabled: boolean;
  onChange: () => void;
  className: string;
}) {
  const tab = useStore(tabsStore, (s) => findTab(s, tabId));
  const ws = useStore(workspacesStore, (s) => workspaceById(s, tab?.workspaceId ?? ""));
  const config = useStore(configStore, (s) => s);
  const role = useChatRole(tabId);
  const [query, setQuery] = useState("");
  if (!ws || !tab?.pendingLaunch) return null;
  const choices = botLaunchesFor(config, ws);
  const original = tab.originalAgentId ?? tab.agentId;
  const select = (agentId?: string, launchId?: string) => {
    const current = tabsStore.get(tabId);
    if (!current?.pendingLaunch || current.starting || disabled || !agentId || launchId === current.launchId) return;
    onChange();
    tabsStore.updateTab(tabId, { agentId, launchId, originalAgentId: original, command: "", startCommand: "" });
  };
  return (
    <DropdownMenu onOpenChange={() => setQuery("")}>
      <DropdownMenuTrigger asChild>
        <button
          type="button"
          className={className}
          disabled={disabled || tab.starting}
          aria-label={"Ruolo: " + (role?.name ?? "Nessun ruolo")}
          title={role?.name ?? "Scegli ruolo"}
        >
          <ContactRound className="size-4 shrink-0" />
          <span className="hidden truncate @[540px]:inline">{role?.name ?? "Ruolo"}</span>
          <ChevronDown className="hidden size-3 shrink-0 @[540px]:block" />
        </button>
      </DropdownMenuTrigger>
      <DropdownMenuContent
        side="top"
        align="start"
        className="max-h-[min(60vh,var(--radix-dropdown-menu-content-available-height))] w-72 overflow-y-auto"
      >
        <input
          aria-label="Cerca ruolo"
          placeholder="Cerca ruolo…"
          className="mb-1 w-full rounded-md border bg-base px-2 py-1.5 text-xs"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          onKeyDown={(e) => {
            if (!["Escape", "ArrowDown", "ArrowUp", "Tab"].includes(e.key)) e.stopPropagation();
          }}
        />
        <DropdownMenuItem onSelect={() => select(original, "builtin:" + original)}>
          Nessun ruolo {!role && <Check className="ml-auto size-4" />}
        </DropdownMenuItem>
        {choices
          .filter((x) => x.name.toLowerCase().includes(query.trim().toLowerCase()))
          .map((x) => {
            const agent = x.agent_id;
            const reason =
              x.blocked_reason ??
              (!agent || !chatAvailable(config.agentProfiles, agent)
                ? "Chat non disponibile"
                : launchBlockReason({ agent_id: agent }, config.integrations, workspaceEnvKey(ws)));
            const bot = config.botSettings.agents.find((b) => b.id === x.bot_id);
            return (
              <DropdownMenuItem
                key={x.id}
                textValue={x.name}
                disabled={!!reason}
                onSelect={() => select(agent ?? undefined, x.id)}
                title={reason ?? bot?.task}
              >
                <span className="min-w-0">
                  <span className="block truncate">{x.name}</span>
                  <span className="block truncate text-[11px] text-faint">
                    {reason ?? [x.agent_name, bot?.skill?.id].filter(Boolean).join(" · ")}
                  </span>
                </span>
                {role?.id === x.bot_id && <Check className="ml-auto size-4" />}
              </DropdownMenuItem>
            );
          })}
        <DropdownMenuItem onSelect={() => setTimeout(() => uiStore.openSettings("roles"), 0)}>
          <Settings className="size-4" />
          Gestisci ruoli
        </DropdownMenuItem>
      </DropdownMenuContent>
    </DropdownMenu>
  );
}
