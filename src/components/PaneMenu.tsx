import { useRef } from "react";
import { Ellipsis, ExternalLink, Maximize2, MessageSquare, Minimize2, SquareTerminal, X } from "lucide-react";
import { spawnTab } from "../app/actions/tabs";
import { hideTerminalPeek, showTerminalPeek } from "../app/actions/terminalPeek";
import { focusTerminal } from "../app/actions/view";
import { configStore } from "../stores/config";
import { tabsStore } from "../stores/tabs";
import { workspacesStore } from "../stores/workspaces";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "./ui/dropdown-menu";

interface Props {
  tabId: string;
  /** La sessione, per l'etichetta accessibile del pulsante. */
  name: string;
  /** Utilizzo di token della sessione dell'agente. */
  usage?: { text: string; title: string };
  /** "Nuova chat con altro ruolo": solo per le sessioni dell'utente con la chat. */
  canStartChat: boolean;
  /** Il riquadro del terminale sotto la chat e' aperto; assente = non si vede la chat. */
  peekOpen?: boolean;
  maximized: boolean;
  /** Il pannello e' nella dashboard dei terminali: si puo' aprire nel suo workspace. */
  inDashboard: boolean;
  onToggleMaximize: () => void;
  onClose: () => void;
}

const ICON_BTN =
  "grid h-7 w-7 flex-shrink-0 place-items-center rounded-md text-text-secondary transition-colors hover:bg-surface-2 hover:text-foreground focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring";

/** Menu ⋯ dell'intestazione di una sessione, con le azioni del pannello. */
export default function PaneMenu({
  tabId,
  name,
  usage,
  canStartChat,
  peekOpen,
  maximized,
  inDashboard,
  onToggleMaximize,
  onClose,
}: Props) {
  const peekChosen = useRef(false);
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <button
          type="button"
          onDoubleClick={(e) => e.stopPropagation()}
          className={ICON_BTN}
          title="Altre azioni"
          aria-label={`Altre azioni per ${name}`}
        >
          <Ellipsis className="h-4 w-4" aria-hidden="true" />
        </button>
      </DropdownMenuTrigger>
      <DropdownMenuContent
        align="end"
        className="w-64"
        onCloseAutoFocus={(e) => {
          if (!peekChosen.current) return;
          // Il fuoco va dove porta la scelta, non al pulsante del menu.
          e.preventDefault();
          peekChosen.current = false;
          if (peekOpen) hideTerminalPeek(tabId);
          else showTerminalPeek(tabId);
        }}
      >
        {usage && (
          <>
            <DropdownMenuLabel className="font-mono text-[11px] font-normal text-faint" title={usage.title}>
              {usage.text}
            </DropdownMenuLabel>
            <DropdownMenuSeparator />
          </>
        )}
        {canStartChat && (
          <DropdownMenuItem
            className="flex items-center gap-2"
            onSelect={() => {
              const tab = tabsStore.get(tabId);
              if (!tab) return;
              const ws = workspacesStore.get(tab.workspaceId);
              const launch = configStore.getState().builtinLaunches.find((x) => x.agent_id === tab.agentId);
              if (ws) spawnTab(ws, launch);
            }}
          >
            <MessageSquare className="size-3.5" /> Nuova chat con altro ruolo
          </DropdownMenuItem>
        )}
        {peekOpen !== undefined && (
          <DropdownMenuItem
            className="flex items-center gap-2"
            onSelect={() => {
              peekChosen.current = true;
            }}
          >
            <SquareTerminal className="h-3.5 w-3.5" aria-hidden="true" />
            {peekOpen ? "Nascondi il terminale sotto la chat" : "Mostra il terminale sotto la chat"}
            <small className="ml-auto font-mono text-[11px] text-faint">F6</small>
          </DropdownMenuItem>
        )}
        {inDashboard && (
          <DropdownMenuItem className="flex items-center gap-2" onSelect={() => focusTerminal(tabId)}>
            <ExternalLink className="h-3.5 w-3.5" aria-hidden="true" />
            Apri nel workspace
          </DropdownMenuItem>
        )}
        <DropdownMenuItem className="flex items-center gap-2" onSelect={onToggleMaximize}>
          {maximized ? <Minimize2 className="h-3.5 w-3.5" /> : <Maximize2 className="h-3.5 w-3.5" />}
          {maximized ? (inDashboard ? "Torna alla griglia" : "Ripristina") : "Massimizza"}
          <small className="ml-auto font-mono text-[11px] text-faint">Ctrl+Maiusc+M</small>
        </DropdownMenuItem>
        <DropdownMenuSeparator />
        <DropdownMenuItem
          className="flex items-center gap-2 text-destructive focus:text-destructive"
          onSelect={onClose}
        >
          <X className="h-3.5 w-3.5" />
          Chiudi la sessione
        </DropdownMenuItem>
      </DropdownMenuContent>
    </DropdownMenu>
  );
}
