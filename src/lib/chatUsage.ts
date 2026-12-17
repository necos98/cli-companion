import type { ChatSessionUsage } from "../bindings/ChatSessionUsage.ts";
import type { SessionUsage } from "../bindings/SessionUsage.ts";
import type { ChatItem } from "../bindings/ChatItem.ts";

/** I turni visibili sono solo un ripiego se manca il totale della sessione. */
export function turnTotals(items: Record<string, ChatItem>): ChatSessionUsage | null {
  let totals: ChatSessionUsage | null = null;
  for (const item of Object.values(items)) {
    if (item.kind !== "turn-end" || !item.usage) continue;
    totals ??= { input_tokens: 0, output_tokens: 0, context_tokens: null, context_window: null };
    totals.input_tokens = (totals.input_tokens ?? 0) + item.usage.input_tokens;
    totals.output_tokens = (totals.output_tokens ?? 0) + item.usage.output_tokens;
  }
  return totals;
}

export function usageStats(live?: ChatSessionUsage | null, transcript?: SessionUsage) {
  const used = live?.context_tokens ?? transcript?.context_tokens ?? null;
  const limit = live?.context_window && live.context_window > 0 ? live.context_window : null;
  const known = used !== null && limit !== null;
  return {
    used,
    limit,
    remaining: known ? Math.max(0, limit - used) : null,
    percent: known ? Math.min(100, (100 * used) / limit) : null,
    input: transcript?.main.input_tokens ?? live?.input_tokens ?? null,
    output: transcript?.main.output_tokens ?? live?.output_tokens ?? null,
  };
}
