import { useEffect, useState } from "react";
import { Code2, GitBranch, MessageSquare, SquareTerminal } from "lucide-react";
import type { TabStatus } from "../lib/agents";
import { tabBadge } from "../lib/automation";
import { elapsedPrecise, elapsedShort, sessionDot } from "../lib/chatSession";
import type { BranchLabel } from "../lib/gitInfo";
import type { StatusTone } from "../lib/status";
import { cn } from "../lib/utils";
import type { PaneView } from "../stores/paneView";
import PaneMenu from "./PaneMenu";
import StatusState from "./StatusState";
import WorkspaceFavicon from "./WorkspaceFavicon";

/** Il progetto di un pannello, mostrato per primo quando i pannelli sono di progetti diversi. */
export interface PaneProject {
  id: string;
  name: string;
}

interface Props {
  tabId: string;
  /** Titolo automatico della sessione (chat, task o avvio + terminale). */
  label: string;
  /** Nome del ruolo (Bot) da cui è nata la sessione, prima del titolo. */
  prefix?: string;
  /** Dashboard dei terminali: icona e nome del progetto aprono l'intestazione, che non si trascina. */
  project?: PaneProject;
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

/** Sotto quale larghezza del pannello cede il posto ciò che è secondario: dettagli, branch e parole dei pulsanti. */
interface Yields {
  details: string;
  branch: string;
  buttonText: string;
}

const YIELDS: Yields = {
  details: "@max-[560px]:hidden",
  branch: "@max-[800px]:hidden",
  buttonText: "@max-[720px]:sr-only",
};

/** Nella dashboard c'è anche il progetto: il resto cede prima, così progetto e task restano leggibili. */
const DASHBOARD_YIELDS: Yields = {
  details: "@max-[960px]:hidden",
  branch: "@max-[1100px]:hidden",
  buttonText: "@max-[960px]:sr-only",
};

interface ViewSwitchProps {
  current: PaneView;
  onChange: (view: PaneView) => void;
  textClass: string;
}

/** Chat · Terminale: cosa mostra il pannello. */
function ViewSwitch({ current, onChange, textClass }: ViewSwitchProps) {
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
          <span className={textClass}>{label}</span>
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
function StatePill({
  tone,
  startedAt,
  className,
}: {
  tone: StatusTone;
  startedAt: number | undefined;
  className?: string;
}) {
  const running = tone === "run";
  const ms = useElapsed(running ? startedAt : undefined, 1000);
  return (
    <StatusState
      tone={tone}
      variant="pill"
      elapsed={ms === null ? null : elapsedPrecise(ms)}
      className={cn("flex-shrink-0", className)}
    />
  );
}

/**
 * Intestazione di una sessione, come nel prototipo: stato, titolo, agente,
 * branch e tempo trascorso; a destra Chat · Terminale, "Modifiche N" e il menu ⋯
 * con le azioni del pannello. Trascinabile per riordinare i pannelli.
 * Nella dashboard dei terminali (`project`) vengono prima icona e nome del progetto e
 * il titolo, che nei riquadri stretti restano quando il resto cede il posto.
 */
export default function PaneHeader({
  label,
  prefix,
  project,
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
  const dot = sessionDot(status.tone, automation?.status);
  const badge = tabBadge({ automation, intake });
  // Da fermo si mostra da quanto è aperta (ogni 30 secondi); mentre lavora il tempo sta nella pillola.
  const sinceOpen = useElapsed(dot === "run" ? undefined : startedAt, 30_000);
  const elapsed = sinceOpen === null ? null : elapsedShort(sinceOpen);
  const yields = project ? DASHBOARD_YIELDS : YIELDS;
  const title = [project?.name, prefix, label].filter(Boolean).join(" / ");
  return (
    <div
      draggable={!project}
      onDragStart={onDragStart}
      onDragEnd={onDragEnd}
      onDoubleClick={onToggleMaximize}
      title={automation ? `${title}\n${automation.tooltip}` : title}
      className={cn(
        "flex h-[38px] flex-shrink-0 select-none items-center gap-1 @[500px]:gap-2.5 border-b bg-pane-header pl-3 pr-1.5",
        !project && "cursor-grab active:cursor-grabbing",
        project && dot === "wait" && "bg-status-attention/15",
      )}
    >
      {project ? (
        <>
          <WorkspaceFavicon workspaceId={project.id} name={project.name} />
          <span className="max-w-[45%] flex-shrink-0 truncate text-[13.5px] @max-[760px]:max-w-[30%] font-semibold text-foreground">
            {project.name}
          </span>
          <span className="text-faint" aria-hidden="true">
            /
          </span>
        </>
      ) : (
        <StatePill tone={dot} startedAt={startedAt} />
      )}
      {prefix && !project && (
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
      {project && <StatePill tone={dot} startedAt={startedAt} className="h-[22px] px-2 text-xs" />}
      {agentName && (
        <span className={cn("flex-shrink-0 whitespace-nowrap font-mono text-[11.5px] text-faint", yields.details)}>
          {agentName}
        </span>
      )}
      {badge && (
        <span
          title={badge.title}
          className={cn("flex-shrink-0 font-mono text-[9.5px] uppercase tracking-wide text-faint", yields.details)}
        >
          {badge.text}
        </span>
      )}
      {branch && (
        <span
          title={`${branch.title}\n${branch.name}`}
          className={cn(
            "inline-flex h-[22px] min-w-0 flex-shrink items-center gap-[5px] rounded-[5px] border px-[7px] font-mono text-[11.5px] text-text-secondary",
            yields.branch,
          )}
        >
          <GitBranch className="h-3 w-3 flex-none" aria-hidden="true" />
          <span className="truncate">{branch.name}</span>
        </span>
      )}
      {elapsed && (
        <span
          className={cn("flex-shrink-0 whitespace-nowrap font-mono text-[11.5px] text-faint", yields.details)}
          title="Tempo trascorso"
        >
          {elapsed}
        </span>
      )}
      <span className="flex-1" />
      {view && <ViewSwitch current={view.current} onChange={view.onChange} textClass={yields.buttonText} />}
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
          <span className={yields.buttonText}>{changes > 0 ? "Modifiche" : "File"}</span>
          {changes > 0 && <span className="font-mono">{changes}</span>}
        </button>
      )}
      <PaneMenu
        tabId={tabId}
        name={project ? `${project.name} / ${label}` : label}
        usage={usage}
        canStartChat={view !== undefined && !automation}
        peekOpen={peekOpen}
        maximized={maximized}
        inDashboard={project !== undefined}
        onToggleMaximize={onToggleMaximize}
        onClose={onClose}
      />
    </div>
  );
}
