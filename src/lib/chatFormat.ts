// Testi e classificazioni della chat, puri: la vista li usa senza logica propria.

import type { ChatFeatures } from "../bindings/ChatFeatures.ts";
import type { ChatItem } from "../bindings/ChatItem.ts";
import type { FileDiff } from "../bindings/FileDiff.ts";
import type { NoticeLevel } from "../bindings/NoticeLevel.ts";
import type { PermissionDecision } from "../bindings/PermissionDecision.ts";
import type { PermissionState } from "../bindings/PermissionState.ts";
import type { TodoStatus } from "../bindings/TodoStatus.ts";
import type { ToolStatus } from "../bindings/ToolStatus.ts";
import type { TurnOutcome } from "../bindings/TurnOutcome.ts";
import { formatTokens } from "./usage.ts";

export type DiffLineKind = "add" | "del" | "hunk" | "meta" | "ctx";

const DIFF_META_PREFIXES = ["+++ ", "--- ", "diff ", "index ", "new file", "deleted file", "similarity ", "rename "];

/** Natura di una riga di un diff unificato. */
export function diffLineKind(line: string): DiffLineKind {
  if (DIFF_META_PREFIXES.some((p) => line.startsWith(p))) return "meta";
  if (line.startsWith("@@")) return "hunk";
  if (line.startsWith("+")) return "add";
  if (line.startsWith("-")) return "del";
  return "ctx";
}

export interface DiffStats {
  added: number;
  removed: number;
}

/** Righe aggiunte e tolte di un diff unificato (intestazioni escluse). */
export function diffStats(patch: string): DiffStats {
  let added = 0;
  let removed = 0;
  for (const line of patch.split("\n")) {
    const kind = diffLineKind(line);
    if (kind === "add") added += 1;
    else if (kind === "del") removed += 1;
  }
  return { added, removed };
}

/** Somma delle statistiche di piu' file; null se non c'e' nessun diff. */
export function diffsStats(diffs: readonly Pick<FileDiff, "patch">[]): DiffStats | null {
  if (diffs.length === 0) return null;
  return diffs.reduce<DiffStats>(
    (sum, d) => {
      const s = diffStats(d.patch);
      return { added: sum.added + s.added, removed: sum.removed + s.removed };
    },
    { added: 0, removed: 0 },
  );
}

const PERMISSION_LABELS: Record<PermissionDecision, string> = {
  once: "Consenti",
  always: "Consenti sempre",
  reject: "Nega",
};

export function permissionLabel(decision: PermissionDecision): string {
  return PERMISSION_LABELS[decision];
}

/** Esito di un permesso non piu' aperto; null se e' ancora in attesa. */
export function permissionStateLabel(state: PermissionState): string | null {
  switch (state.kind) {
    case "open":
      return null;
    case "expired":
      return "Non più in attesa";
    case "in-terminal":
      return "Da rispondere nel terminale";
    case "answered":
      return state.decision === "reject" ? "Negato" : state.decision === "always" ? "Consentito sempre" : "Consentito";
  }
}

/** Il permesso e' aperto e l'integrazione permette di rispondere dalla chat. */
export function canAnswerPermission(item: ChatItem, features: ChatFeatures | null): boolean {
  return item.kind === "permission" && item.state.kind === "open" && features?.permission_reply === true;
}

/** Nella chat c'e' una card di permesso a cui rispondere da qui. */
export function hasAnswerablePermission(items: Iterable<ChatItem>, features: ChatFeatures | null): boolean {
  for (const item of items) if (canAnswerPermission(item, features)) return true;
  return false;
}

const TOOL_STATUS_LABELS: Record<ToolStatus, string> = {
  pending: "In attesa",
  running: "In corso",
  done: "Completato",
  error: "Errore",
};

export function toolStatusLabel(status: ToolStatus): string {
  return TOOL_STATUS_LABELS[status];
}

const TODO_STATUS_LABELS: Record<TodoStatus, string> = {
  pending: "Da fare",
  "in-progress": "In corso",
  done: "Fatto",
};

export function todoStatusLabel(status: TodoStatus): string {
  return TODO_STATUS_LABELS[status];
}

const OUTCOME_LABELS: Record<TurnOutcome, string> = {
  ok: "Turno completato",
  interrupted: "Turno interrotto",
  failed: "Turno fallito",
};

export function turnOutcomeLabel(outcome: TurnOutcome): string {
  return OUTCOME_LABELS[outcome];
}

const NOTICE_LABELS: Record<NoticeLevel, string> = { info: "Informazione", warn: "Avviso", error: "Errore" };

export function noticeLevelLabel(level: NoticeLevel): string {
  return NOTICE_LABELS[level];
}

/** Token di un turno, in forma compatta ("12k in · 3k out"). */
export function usageLabel(usage: { input_tokens: number; output_tokens: number }): string {
  return `${formatTokens(usage.input_tokens)} in · ${formatTokens(usage.output_tokens)} out`;
}
