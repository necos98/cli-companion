import { spawnTab } from "../app/actions/tabs";
import { hideTerminalPeek, showTerminalPeek } from "../app/actions/terminalPeek";
import { tabsStore } from "../stores/tabs";
import { workspacesStore } from "../stores/workspaces";
import { configStore } from "../stores/config";
import { useEffect, useRef, useState } from "react";
import { Code2, Ellipsis, GitBranch, Maximize2, MessageSquare, Minimize2, SquareTerminal, X } from "lucide-react";
import type { TabStatus } from "../lib/agents";
import { tabBadge } from "../lib/automation";
import { elapsedPrecise, elapsedShort, sessionDot } from "../lib/chatSession";
import type { BranchLabel } from "../lib/gitInfo";
import type { StatusTone } from "../lib/status";
import { cn } from "../lib/utils";
import type { PaneView } from "../stores/paneView";
import StatusState from "./StatusState";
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
  /** Titolo automatico della sessione (chat, task o avvio + terminale). */
  label: string;
  /** Nome del workspace, mostrato come prefisso "workspace / label" nella vista globale. */
  prefix?: string;
  status: TabStatus;
  /** Sessione automatica (worker): stato e tooltip; assente = tab normale. */
  automation?: { status: string; tooltip: string };
  /** Tab con il ruolo Task Intake: etichetta discreta INTAKE. */
  intake?: boolean;
  /** Utilizzo di token della sessione dell'agente (nel menu ⋯). */
  usage?: { text: string; title: string };
  /** Branch del terminale (del task per un worker, altrimenti del checkout principale); assente = non è un repository. */
  branch?: BranchLabel | null;
  /** Selettore Chat · Terminale; assente = il tab non ha la vista Chat. */
  view?: { current: PaneView; onChange: (view: PaneView) => void };
  /** Il riquadro del terminale sotto la chat e' aperto; assente = non si vede la chat. */
  peekOpen?: boolean;
  /** Il pannello riceve la tastiera. */
  focused?: boolean;
  maximized: boolean;
  onToggleMaximize: () => void;
  onClose: () => void;
  onDragStart: (e: React.DragEvent) => void;
  onDragEnd: () => void;
  // fase 4a: chat
  /** Nome dell'agente della sessione; assente = shell. */
  agentName?: string | null;
  /** Inizio della sessione (ms), per il tempo trascorso. */
  startedAt?: number;
  /** File modificati nella sessione: 0 o assente = il pulsante dice "File". */
  changes?: number;
  /** Il pannello destro (Modifiche e File) e' aperto. */
  panelOpen?: boolean;
  /** Apre o chiude il pannello destro; assente = il pulsante non c'e'. */
  onTogglePanel?: () => void;
}

const VIEWS: { id: PaneView; label: string; icon: typeof MessageSquare }[] = [
  { id: "chat", label: "Chat", icon: MessageSquare },
  { id: "terminal", label: "Terminale", icon: SquareTerminal },
];

/** Chat · Terminale: cosa mostra il pannello. */
function ViewSwitch({ current, onChange }: { current: PaneView; onChange: (view: PaneView) => void }) {
  return (
    <div
      role="group"
      aria-label="Vista della sessione"
      className="flex flex-shrink-0 gap-0.5 rounded-[7px] border bg-base p-0.5"
    >
      {VIEWS.map(({ id, label, icon: Icon }) => (
        <button
          key={id}
          type="button"
          onClick={() => onChange(id)}
          onDoubleClick={(e) => e.stopPropagation()}
          aria-pressed={current === id}
          className={cn(
            "inline-flex h-[22px] items-center gap-1.5 rounded-[5px] px-2 text-xs transition-colors focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring",
            current === id ? "bg-surface-2 text-foreground" : "text-faint hover:text-foreground",
          )}
        >
          <Icon className="h-3.5 w-3.5" aria-hidden="true" />
          <span className="@max-[720px]:sr-only">{label}</span>
        </button>
      ))}
    </div>
  );
}

/** Il tempo trascorso, aggiornato ogni 30 secondi (ogni secondo mentre si mostra nella pillola). */
function useElapsed(startedAt: number | undefined, everyMs: number): number | null {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    if (startedAt === undefined) return;
    setNow(Date.now());
    const id = setInterval(() => setNow(Date.now()), everyMs);
    return () => clearInterval(id);
  }, [startedAt, everyMs]);
  return startedAt === undefined ? null : now - startedAt;
}

/**
 * Pillola grande dello stato: pallino e parola, con il tempo mentre lavora ("Al lavoro · 1m 12s"). Ha un
 * orologio suo, così a ogni secondo si ridisegna solo lei e non l'intestazione.
 */
function StatePill({ tone, startedAt }: { tone: StatusTone; startedAt: number | undefined }) {
  const running = tone === "run";
  const ms = useElapsed(running ? startedAt : undefined, 1000);
  return (
    <StatusState
      tone={tone}
      variant="pill"
      elapsed={ms === null ? null : elapsedPrecise(ms)}
      className="flex-shrink-0"
    />
  );
}

const ICON_BTN =
  "grid h-7 w-7 flex-shrink-0 place-items-center rounded-md text-text-secondary transition-colors hover:bg-surface-2 hover:text-foreground focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring";

/**
 * Intestazione di una sessione, come nel prototipo: stato, titolo, agente,
 * branch e tempo trascorso; a destra Chat · Terminale, "Modifiche N" e il menu ⋯
 * con le azioni del pannello. Trascinabile per riordinare i pannelli.
 */
export default function PaneHeader({
  label,
  prefix,
  tabId,
  status,
  automation,
  intake,
  usage,
  branch,
  view,
  peekOpen,
  focused = false,
  maximized,
  onToggleMaximize,
  onClose,
  onDragStart,
  onDragEnd,
  agentName,
  startedAt,
  changes = 0,
  panelOpen = false,
  onTogglePanel,
}: Props) {
  const peekChosen = useRef(false);
  const dot = sessionDot(status.tone, automation?.status);
  const badge = tabBadge({ automation, intake });
  // Da fermo si mostra da quanto è aperta (ogni 30 secondi); mentre lavora il tempo sta nella pillola.
  const sinceOpen = useElapsed(dot === "run" ? undefined : startedAt, 30_000);
  const elapsed = sinceOpen === null ? null : elapsedShort(sinceOpen);
  const title = prefix ? `${prefix} / ${label}` : label;
  return (
    <div
      draggable
      onDragStart={onDragStart}
      onDragEnd={onDragEnd}
      onDoubleClick={onToggleMaximize}
      title={automation ? `${title}\n${automation.tooltip}` : title}
      className="flex h-[38px] flex-shrink-0 cursor-grab select-none items-center gap-1 @[500px]:gap-2.5 border-b bg-pane-header pl-3 pr-1.5 active:cursor-grabbing"
    >
      <StatePill tone={dot} startedAt={startedAt} />
      {prefix && (
        <>
          <span className="max-w-[30%] flex-shrink truncate text-xs text-faint">{prefix}</span>
          <span className="text-faint" aria-hidden="true">
            /
          </span>
        </>
      )}
      <span
        className={cn("min-w-0 truncate text-[13px] font-medium", focused ? "text-foreground" : "text-text-secondary")}
      >
        {label}
      </span>
      {agentName && (
        <span className="flex-shrink-0 whitespace-nowrap font-mono text-[11.5px] text-faint @max-[560px]:hidden">
          {agentName}
        </span>
      )}
      {badge && (
        <span
          title={badge.title}
          className="flex-shrink-0 font-mono text-[9.5px] uppercase tracking-wide text-faint @max-[560px]:hidden"
        >
          {badge.text}
        </span>
      )}
      {branch && (
        <span
          title={`${branch.title}\n${branch.name}`}
          className="inline-flex h-[22px] min-w-0 flex-shrink items-center gap-[5px] rounded-[5px] border px-[7px] font-mono text-[11.5px] text-text-secondary @max-[800px]:hidden"
        >
          <GitBranch className="h-3 w-3 flex-none" aria-hidden="true" />
          <span className="truncate">{branch.name}</span>
        </span>
      )}
      {elapsed && (
        <span
          className="flex-shrink-0 whitespace-nowrap font-mono text-[11.5px] text-faint @max-[560px]:hidden"
          title="Tempo trascorso"
        >
          {elapsed}
        </span>
      )}
      <span className="flex-1" />
      {view && <ViewSwitch current={view.current} onChange={view.onChange} />}
      {onTogglePanel && (
        <button
          type="button"
          onClick={onTogglePanel}
          onDoubleClick={(e) => e.stopPropagation()}
          aria-pressed={panelOpen}
          title="Modifiche e file del progetto"
          className={cn(
            "inline-flex h-6 flex-shrink-0 items-center gap-1.5 rounded-md border border-border-strong px-2 text-xs hover:bg-surface-2 focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring",
            panelOpen ? "bg-surface-2" : "bg-surface",
          )}
        >
          <Code2 className="h-3.5 w-3.5" aria-hidden="true" />
          <span className="@max-[720px]:sr-only">{changes > 0 ? "Modifiche" : "File"}</span>
          {changes > 0 && <span className="font-mono">{changes}</span>}
        </button>
      )}
      <DropdownMenu>
        <DropdownMenuTrigger asChild>
          <button
            type="button"
            onDoubleClick={(e) => e.stopPropagation()}
            className={ICON_BTN}
            title="Altre azioni"
            aria-label={`Altre azioni per ${label}`}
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
          {view && !automation && (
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
          <DropdownMenuItem className="flex items-center gap-2" onSelect={onToggleMaximize}>
            {maximized ? <Minimize2 className="h-3.5 w-3.5" /> : <Maximize2 className="h-3.5 w-3.5" />}
            {maximized ? "Ripristina" : "Massimizza"}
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
    </div>
  );
}
