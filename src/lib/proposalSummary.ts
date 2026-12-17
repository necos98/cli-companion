import type { BoardView } from "./board.ts";
import type { ProjectView } from "./project.ts";

export function proposalSummary(tabId: string, board?: BoardView, project?: ProjectView) {
  const tasks = board?.proposals.filter((p) => p.source_tab === tabId) ?? [];
  const settings = board?.settings_proposals.filter((p) => p.source_tab === tabId).length ?? 0;
  const plans = project?.proposals.filter((p) => p.source_tab === tabId).length ?? 0;
  const count = tasks.length + settings + plans;
  const details = [
    tasks.length ? tasks.reduce((n, p) => n + p.tasks.length, 0) + " task" : "",
    plans ? plans + (plans === 1 ? " piano" : " piani") : "",
    settings ? "impostazioni" : "",
  ]
    .filter(Boolean)
    .join(" · ");
  return { count, label: count ? count + (count === 1 ? " proposta" : " proposte") + " da decidere · " + details : "" };
}
