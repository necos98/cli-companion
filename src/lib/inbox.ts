// "In attesa di te": tutto ciò che aspetta l'utente in tutti i workspace, in un tipo solo. Unisce ciò che
// prima stava in "Serve a te" del pannello Task (terminali che aspettano una risposta, domande e permessi dei
// worker, task falliti) e le proposte che si decidevano in quattro posti (di task dal Task Intake o dal
// revisore, di impostazioni, di Piano). Funzioni pure a zero dipendenze, importabili dall'app e dai test.

import { displayStatus, formatDuration, isWaiting, shortReport } from "./board.ts";
import type { BoardView, Proposal, SettingsProposalView, Task } from "./board.ts";
import type { ProjectProposal } from "./project.ts";
import { proposalHeading } from "./review.ts";
import { failureReason } from "./taskPanel.ts";

/**
 * Tipo della voce. `question`, `permission` e `waiting` sono di un worker (a una domanda si risponde
 * dalla voce stessa, alle altre attese nella sua sessione), `session` è un terminale dell'utente che aspetta
 * una risposta, `failed` un task fallito; le proposte si decidono dalla voce stessa.
 */
export type InboxKind =
  | "question"
  | "permission"
  | "waiting"
  | "session"
  | "failed"
  | "task-proposal"
  | "settings-proposal"
  | "project-proposal";

/** Azione primaria: andare alla sessione, rivedere (e decidere) una proposta, riprovare un task. */
export type InboxAction = "open-session" | "open-task" | "review" | "retry";

/** Ciò che serve per mostrare e decidere la voce, oltre all'intestazione. */
export type InboxSource =
  | { kind: "task"; task: Task }
  | { kind: "session" }
  | { kind: "task-proposal"; proposal: Proposal }
  | { kind: "settings-proposal"; proposal: SettingsProposalView }
  | { kind: "project-proposal"; proposal: ProjectProposal };

export interface InboxItem {
  /** Chiave stabile (React, voce aperta). */
  id: string;
  kind: InboxKind;
  workspaceId: string;
  /** Tipo in parole ("Domanda", "Proposta di task"…). */
  label: string;
  title: string;
  subtitle: string;
  /** Da quando aspetta (ms); `null` se non si sa. */
  at: number | null;
  action: InboxAction;
  /** Testo del bottone dell'azione primaria. */
  actionLabel: string;
  /** Colore dello stato: aspetta te (ambra) o fallito (rosso). */
  tone: "wait" | "err";
  /** Sessione da aprire (terminale dell'utente o del worker), se è ancora aperta. */
  sessionKey: string | null;
  /** Task della voce (domande, permessi, fallimenti). */
  taskId: string | null;
  source: InboxSource;
}

/** Una sessione aperta, come la vede "In attesa di te". */
export interface InboxSession {
  key: string;
  workspaceId: string;
  label: string;
  /** La sessione aspetta una risposta (stato ❗ dell'agente). */
  waiting: boolean;
  /** Sessione di un worker: la sua attesa arriva già dal task. */
  worker: boolean;
}

export interface InboxInput {
  workspaces: ReadonlyArray<{ id: string; project_enabled?: boolean | null }>;
  boards: Readonly<Record<string, Pick<BoardView, "tasks" | "proposals" | "settings_proposals">>>;
  /** Proposte di Piano per workspace (contano solo con il Piano acceso). */
  projectProposals: Readonly<Record<string, readonly ProjectProposal[]>>;
  sessions: readonly InboxSession[];
  /** Il tab del worker è ancora aperto? (senza tab si apre il task) */
  isTabOpen: (key: string) => boolean;
}

/** Ordine dei gruppi: prima chi aspetta in una sessione, poi le proposte, poi i fallimenti. */
const GROUP: Record<InboxKind, number> = {
  question: 0,
  permission: 0,
  waiting: 0,
  session: 0,
  "task-proposal": 1,
  "settings-proposal": 1,
  "project-proposal": 1,
  failed: 2,
};

const firstLine = (text: string, max = 140): string => {
  const line = text.trim().split(/\r?\n/, 1)[0] ?? "";
  return line.length > max ? `${line.slice(0, max - 1)}…` : line;
};

const plural = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;

const WAIT_LABEL = { question: "Domanda", permission: "Permesso", waiting: "Aspetta te" } as const;

/** Voce di un worker che aspetta l'utente: domanda, permesso o attesa generica. */
function waitingTaskItem(workspaceId: string, task: Task, question: boolean, open: boolean): InboxItem {
  const session = open && task.session ? task.session : null;
  const kind: keyof typeof WAIT_LABEL = question
    ? "question"
    : task.worker_status === "needs_input"
      ? "permission"
      : "waiting";
  const label = WAIT_LABEL[kind];
  const subtitle =
    kind === "question"
      ? firstLine(task.question?.text ?? "") || "Domanda del worker"
      : kind === "permission"
        ? "Chiede un permesso nella sua sessione"
        : "Aspetta una risposta nella sua sessione";
  return {
    id: `${kind}:${workspaceId}:${task.id}`,
    kind,
    workspaceId,
    label,
    title: `#${task.id} ${task.title}`,
    subtitle,
    at: (question ? task.question?.asked_at : undefined) ?? task.updated_at,
    action: session ? "open-session" : "open-task",
    actionLabel: session ? (question ? "Apri la sessione" : "Vai alla sessione") : "Apri il task",
    tone: "wait",
    sessionKey: session,
    taskId: task.id,
    source: { kind: "task", task },
  };
}

function failedItem(workspaceId: string, task: Task, tasks: readonly Task[]): InboxItem {
  const blocking = tasks.filter((t) => isWaiting(t.status) && t.blocked_by.includes(task.id)).length;
  const reason = failureReason(task);
  const subtitle = [reason || "Task fallito", blocking > 0 ? `blocca ${plural(blocking, "task", "task")}` : ""]
    .filter(Boolean)
    .join(" · ");
  return {
    id: `failed:${workspaceId}:${task.id}`,
    kind: "failed",
    workspaceId,
    label: "Fallito",
    title: `#${task.id} ${task.title}`,
    subtitle: firstLine(subtitle),
    at: task.finished_at ?? task.updated_at,
    action: "retry",
    actionLabel: "Riprova",
    tone: "err",
    sessionKey: null,
    taskId: task.id,
    source: { kind: "task", task },
  };
}

export function taskProposalItem(workspaceId: string, proposal: Proposal, tasks: readonly Task[]): InboxItem {
  const heading = proposalHeading(proposal, tasks as Task[]);
  const specs = proposal.tasks;
  const title = specs.length === 1 ? specs[0].title : `${plural(specs.length, "task", "task")} da aggiungere alla coda`;
  return {
    id: `task-proposal:${workspaceId}:${proposal.id}`,
    kind: "task-proposal",
    workspaceId,
    label: "Proposta di task",
    title,
    subtitle: heading.origin ? `Dal revisore di ${heading.origin}` : "Dalla sessione",
    at: proposal.created_at,
    action: "review",
    actionLabel: "Rivedi",
    tone: "wait",
    sessionKey: null,
    taskId: null,
    source: { kind: "task-proposal", proposal },
  };
}

export function settingsProposalItem(workspaceId: string, proposal: SettingsProposalView): InboxItem {
  return {
    id: `settings-proposal:${workspaceId}:${proposal.id}`,
    kind: "settings-proposal",
    workspaceId,
    label: "Impostazioni",
    title: "Modifica delle impostazioni del workspace",
    subtitle: firstLine(proposal.reason) || "Proposta da una sessione",
    at: proposal.created_at,
    action: "review",
    actionLabel: "Rivedi",
    tone: "wait",
    sessionKey: null,
    taskId: null,
    source: { kind: "settings-proposal", proposal },
  };
}

export function projectProposalItem(workspaceId: string, proposal: ProjectProposal): InboxItem {
  const ops = proposal.operations.length;
  return {
    id: `project-proposal:${workspaceId}:${proposal.id}`,
    kind: "project-proposal",
    workspaceId,
    label: "Piano",
    title: firstLine(proposal.reason) || "Modifica del Piano",
    subtitle: plural(ops, "operazione proposta", "operazioni proposte"),
    at: proposal.created_at,
    action: "review",
    actionLabel: "Rivedi",
    tone: "wait",
    sessionKey: null,
    taskId: null,
    source: { kind: "project-proposal", proposal },
  };
}

function sessionItem(s: InboxSession): InboxItem {
  return {
    id: `session:${s.workspaceId}:${s.key}`,
    kind: "session",
    workspaceId: s.workspaceId,
    label: "Sessione",
    title: s.label || "Sessione",
    subtitle: "Aspetta una risposta nel terminale",
    at: null,
    action: "open-session",
    actionLabel: "Vai alla sessione",
    tone: "wait",
    sessionKey: s.key,
    taskId: null,
    source: { kind: "session" },
  };
}

/** Le voci di un workspace, nell'ordine della sua board dentro ogni fonte. */
function workspaceItems(ws: InboxInput["workspaces"][number], input: InboxInput): InboxItem[] {
  const items: InboxItem[] = [];
  for (const s of input.sessions) {
    if (s.workspaceId === ws.id && s.waiting && !s.worker) items.push(sessionItem(s));
  }
  const board = input.boards[ws.id];
  if (board) {
    for (const task of board.tasks) {
      const shown = displayStatus(task);
      if (shown === "question" || shown === "attention") {
        items.push(
          waitingTaskItem(ws.id, task, shown === "question", task.session !== null && input.isTabOpen(task.session)),
        );
      } else if (task.status === "failed") {
        items.push(failedItem(ws.id, task, board.tasks));
      }
    }
    for (const p of board.proposals) items.push(taskProposalItem(ws.id, p, board.tasks));
    for (const p of board.settings_proposals) items.push(settingsProposalItem(ws.id, p));
  }
  if (ws.project_enabled === true) {
    for (const p of input.projectProposals[ws.id] ?? []) items.push(projectProposalItem(ws.id, p));
  }
  return items;
}

/**
 * Tutte le voci di tutti i workspace: prima chi aspetta in una sessione (domande, permessi, terminali), poi
 * le proposte, poi i task falliti; in ogni gruppo prima chi aspetta da più tempo (i tempi sconosciuti in
 * coda), a parità nell'ordine dei workspace.
 */
export function inboxItems(input: InboxInput): InboxItem[] {
  const items = input.workspaces.flatMap((ws) => workspaceItems(ws, input));
  return items
    .map((item, index) => ({ item, index }))
    .sort((a, b) => {
      const group = GROUP[a.item.kind] - GROUP[b.item.kind];
      if (group !== 0) return group;
      const at = (a.item.at ?? Number.MAX_SAFE_INTEGER) - (b.item.at ?? Number.MAX_SAFE_INTEGER);
      return at !== 0 ? at : a.index - b.index;
    })
    .map(({ item }) => item);
}

/** Quante voci per workspace (solo i workspace che ne hanno). */
export function inboxCountByWorkspace(items: readonly InboxItem[]): Record<string, number> {
  const counts: Record<string, number> = {};
  for (const item of items) counts[item.workspaceId] = (counts[item.workspaceId] ?? 0) + 1;
  return counts;
}

/** Voci di un workspace (`null` = tutte). */
export function filterInbox(items: readonly InboxItem[], workspaceId: string | null): readonly InboxItem[] {
  return workspaceId === null ? items : items.filter((i) => i.workspaceId === workspaceId);
}

/** Da quanto aspetta: "ora", "12m fa", "1h 05m fa"; vuoto se non si sa. */
export function inboxAgo(at: number | null, now: number): string {
  if (at === null) return "";
  const ms = now - at;
  return ms < 60_000 ? "ora" : `${formatDuration(ms)} fa`;
}

/** Stesse voci per valore visibile (gli oggetti si ricreano a ogni derivazione). */
export function sameInbox(a: readonly InboxItem[], b: readonly InboxItem[]): boolean {
  return (
    a.length === b.length &&
    a.every((x, i) => {
      const y = b[i];
      return (
        x.id === y.id &&
        x.title === y.title &&
        x.subtitle === y.subtitle &&
        x.at === y.at &&
        x.action === y.action &&
        x.sessionKey === y.sessionKey &&
        x.source.kind === y.source.kind &&
        sameSource(x.source, y.source)
      );
    })
  );
}

function sameSource(a: InboxSource, b: InboxSource): boolean {
  switch (a.kind) {
    case "task":
      return b.kind === "task" && a.task === b.task;
    case "session":
      return true;
    default:
      return "proposal" in b && a.proposal === b.proposal;
  }
}

export interface AttentionInfo {
  /** Tipo della richiesta, in maiuscolo. */
  label: string;
  /** Testo disponibile nella vista: la domanda, o l'ultimo report del worker. Null se non c'e'. */
  text: string | null;
  /** Risposte suggerite dal worker (solo per le domande). */
  options: string[];
}

/** Quanti caratteri dell'ultimo report mostra la voce di un worker in attesa. */
const ATTENTION_REPORT_MAX = 160;

/**
 * Cosa mostra, aperta, la voce di un worker che aspetta l'utente. Una domanda porta il suo testo; per il resto
 * (`needs_input` e' una richiesta di permesso, `idle` un worker fermo) la vista non espone il comando
 * richiesto: si mostra l'ultimo report.
 */
export function attentionInfo(task: Pick<Task, "question" | "worker_status" | "last_report">): AttentionInfo {
  if (task.question)
    return { label: "DOMANDA", text: task.question.text.trim() || null, options: task.question.options ?? [] };
  const report = shortReport(task, ATTENTION_REPORT_MAX);
  return {
    label: task.worker_status === "needs_input" ? "PERMESSO" : "IN ATTESA",
    text: report || null,
    options: [],
  };
}
