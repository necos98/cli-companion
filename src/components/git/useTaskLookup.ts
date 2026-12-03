import { useMemo } from "react";
import type { AgentBot } from "../../bindings/AgentBot";
import type { Task } from "../../lib/board";
import { boardsStore } from "../../stores/boards";
import { configStore } from "../../stores/config";
import { useStore } from "../../hooks/useStore";

export interface TaskLookup {
  taskById: ReadonlyMap<string, Task>;
  bots: readonly AgentBot[];
}

/** I task del workspace per id e i bot configurati: servono a legare commit, branch e PR al task che li ha prodotti. */
export function useTaskLookup(workspaceId: string): TaskLookup {
  const tasks = useStore(boardsStore, (s) => s.boards[workspaceId]?.tasks);
  const bots = useStore(configStore, (s) => s.botSettings.agents);
  return useMemo(() => ({ taskById: new Map((tasks ?? []).map((t) => [t.id, t])), bots }), [tasks, bots]);
}
