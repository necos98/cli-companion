import type { ProposalHistory } from "../bindings/ProposalHistory.ts";
import type { BoardView, Task } from "./board.ts";
import type { ChatBlock } from "./chatBlocks.ts";
import { toolName } from "./chatBlocks.ts";
import { askingTasks } from "./chatQuestions.ts";
import type { AskingTask } from "./chatQuestions.ts";
import { projectProposalItem, settingsProposalItem, taskProposalItem } from "./inbox.ts";
import type { InboxItem } from "./inbox.ts";
import type { ProjectView } from "./project.ts";
import type { ProjectProposal } from "./project.ts";
import { isReplanProposal } from "./projectOps.ts";

export type ChatProposal =
  | { id: string; createdAt: number; pending: InboxItem; history?: never }
  | { id: string; createdAt: number; pending?: never; history: ProposalHistory };

export type ChatProposalBlock = { kind: "proposal"; key: string; proposal: ChatProposal };
export type ChatTimelineBlock = ChatBlock | ChatProposalBlock;

export const chatProposalKey = (id: string) => `proposal:${id}`;

const PROJECT_CREATIONS = {
  create_milestone: ["milestone", "milestone"],
  create_goal: ["obiettivo", "obiettivi"],
  create_backlog_item: ["voce di backlog", "voci di backlog"],
  add_decision: ["decisione", "decisioni"],
} as const;

export function projectProposalSummary(proposal: Pick<ProjectProposal, "operations">): string {
  const { operations } = proposal;
  const parts: string[] = [];
  let rest = operations.length;
  for (const [kind, [one, many]] of Object.entries(PROJECT_CREATIONS)) {
    const count = operations.filter((op) => op.op === kind).length;
    if (count > 0) parts.push(`${count} ${count === 1 ? one : many}`);
    rest -= count;
  }
  if (rest > 0) {
    const qualifier = parts.length ? " altra" : "";
    parts.push(rest === 1 ? `1${qualifier} modifica` : `${rest}${qualifier ? " altre" : ""} modifiche`);
  }
  return parts.join(" · ");
}

export function proposalNeedsReview({ source }: InboxItem): boolean {
  if (source.kind === "settings-proposal") return source.proposal.sensitive.length > 0;
  if (source.kind === "project-proposal") {
    return isReplanProposal(source.proposal) || source.proposal.operations.some((op) => op.op.startsWith("remove_"));
  }
  return false;
}

/** La coda e il Piano sono la fonte delle carte, inclusi gli aggiornamenti dall'Inbox. */
export function sessionProposals(
  tabId: string,
  board?: BoardView,
  project?: ProjectView,
  projectEnabled?: boolean,
): ChatProposal[] {
  const pending: InboxItem[] = [];
  if (board) {
    for (const proposal of board.proposals) {
      if (proposal.source_tab === tabId) pending.push(taskProposalItem(board.workspace_id, proposal, board.tasks));
    }
    for (const proposal of board.settings_proposals) {
      if (proposal.source_tab === tabId) pending.push(settingsProposalItem(board.workspace_id, proposal));
    }
  }
  if (project && projectEnabled) {
    for (const proposal of project.proposals) {
      if (proposal.source_tab === tabId) pending.push(projectProposalItem(project.workspace_id, proposal));
    }
  }
  const entries = new Map<string, ChatProposal>();
  for (const item of pending) {
    if ("proposal" in item.source) {
      const { id, created_at } = item.source.proposal;
      entries.set(id, { id, createdAt: created_at, pending: item });
    }
  }
  for (const history of [...(board?.proposal_history ?? []), ...(project?.proposal_history ?? [])]) {
    if (history.source_tab === tabId) {
      entries.set(history.id, { id: history.id, createdAt: history.created_at, history });
    }
  }
  return [...entries.values()].sort((a, b) => a.createdAt - b.createdAt);
}

const PROPOSAL_TOOLS = new Set(["propose_tasks", "propose_settings", "propose_project_changes"]);

/** Quando il risultato dello strumento è visibile, la scheda resta accanto alla chiamata che l'ha creata. */
export function chatTimeline(blocks: readonly ChatBlock[], proposals: readonly ChatProposal[]): ChatTimelineBlock[] {
  if (proposals.length === 0) return [...blocks];
  const remaining = new Map(proposals.map((proposal) => [proposal.id, proposal]));
  const timeline: ChatTimelineBlock[] = [];
  for (const block of blocks) {
    timeline.push(block);
    if (block.kind !== "activity") continue;
    for (const tool of block.tools) {
      if (!tool.output || !PROPOSAL_TOOLS.has(toolName(tool.name))) continue;
      for (const match of tool.output.matchAll(/\b(?:pp|p|s)-\d+-\d+\b/g)) {
        const proposal = remaining.get(match[0]);
        if (proposal) {
          timeline.push({ kind: "proposal", key: chatProposalKey(proposal.id), proposal });
          remaining.delete(proposal.id);
        }
      }
    }
  }
  for (const proposal of remaining.values()) {
    timeline.push({ kind: "proposal", key: chatProposalKey(proposal.id), proposal });
  }
  return timeline;
}

/** Il task è nato da quella proposta: l'id da solo non basta, perché si può riusare. */
const isProposedTask = (record: ProposalHistory, task: Task): boolean =>
  task.created_at === record.decided_at && record.task_ids.includes(task.id);

/**
 * Le domande in sospeso dei worker nati dalle proposte accettate della chat `tabId`, dalla più vecchia.
 * Quella del worker che lavora nel tab stesso non c'è: ha già la sua scheda (`workerQuestion`).
 */
export function proposedQuestions(tabId: string, board: Pick<BoardView, "tasks" | "proposal_history">): AskingTask[] {
  const accepted = board.proposal_history.filter(
    (record) => record.source_tab === tabId && record.kind === "task" && record.decision === "accepted",
  );
  return askingTasks(board.tasks)
    .filter(({ task }) => task.session !== tabId && accepted.some((record) => isProposedTask(record, task)))
    .sort((a, b) => a.question.asked_at - b.question.asked_at);
}

export function proposalTaskProgress(record: ProposalHistory, tasks: readonly Task[]) {
  const members = new Map(tasks.filter((task) => isProposedTask(record, task)).map((task) => [task.id, task]));
  const archived = new Set(record.archived_task_ids);
  const archivedUnsuccessful = new Set(record.archived_unsuccessful_task_ids);
  let successful = 0;
  let unsuccessful = 0;
  let missing = 0;
  const visible: Task[] = [];
  for (const id of record.task_ids) {
    const task = members.get(id);
    if (task) {
      visible.push(task);
      if (task.status === "done" && task.report?.verdict !== "issues" && task.report?.status !== "failed") successful++;
      else if (task.status === "done" || task.status === "failed") unsuccessful++;
    } else if (archived.has(id)) successful++;
    else if (archivedUnsuccessful.has(id)) unsuccessful++;
    else missing++;
  }
  return { successful, unsuccessful, missing, total: record.task_ids.length, visible };
}
