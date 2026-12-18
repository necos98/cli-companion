// Pallino di un gruppo di workspace: riassume quelli dei suoi workspace. Puro, come `workspaceActivity.ts`.

import { activityState, NO_ACTIVITY } from "./workspaceActivity.ts";
import type { ActivitySignals, ActivityState, WorkspaceActivity } from "./workspaceActivity.ts";

/**
 * Quale pallino prevale nel gruppo. L'ordine è diverso apposta da quello del singolo workspace, dove "appena finito"
 * viene prima: di un gruppo interessa innanzitutto se ci si sta ancora lavorando.
 */
const GROUP_PRECEDENCE: readonly ActivityState[] = ["working", "just-finished", "recently-finished"];

/** Le parole di ciascuno stato, per uno e per più workspace. */
const COUNT_WORDS: Record<ActivityState, readonly [one: string, many: string]> = {
  working: ["al lavoro", "al lavoro"],
  "just-finished": ["appena finito", "appena finiti"],
  "recently-finished": ["finito da poco", "finiti da poco"],
};

/**
 * Stato e parole del pallino di un gruppo ("2 workspace al lavoro, 1 appena finito"); `null` se nessun workspace ne ha
 * uno. `members` sono tutti i suoi workspace, anche quelli nascosti da ricerca e filtri.
 */
export function groupActivity(
  members: readonly { id: string }[],
  signals: ActivitySignals,
  now: number,
): WorkspaceActivity | null {
  const states = members.map((ws) => activityState(signals[ws.id] ?? NO_ACTIVITY, now));
  const counts = GROUP_PRECEDENCE.map((state) => ({ state, count: states.filter((s) => s === state).length })).filter(
    ({ count }) => count > 0,
  );
  if (counts.length === 0) return null;
  const words = counts.map(({ state, count }, i) => {
    const [one, many] = COUNT_WORDS[state];
    return `${count}${i === 0 ? " workspace" : ""} ${count === 1 ? one : many}`;
  });
  return { state: counts[0].state, label: words.join(", ") };
}
