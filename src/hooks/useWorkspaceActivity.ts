import { useCallback } from "react";
import { shallowEqual } from "../lib/store";
import { activitySignals, NO_ACTIVITY, sameSignals } from "../lib/workspaceActivity";
import type { ActivitySignal, ActivitySignals } from "../lib/workspaceActivity";
import { boardsStore } from "../stores/boards";
import { turnEndsStore } from "../stores/turnEnds";
import { visibleWorkspaces, workspacesStore } from "../stores/workspaces";
import { computeSessions, SESSION_STORES } from "./useSessions";
import { useStores } from "./useStore";

const ACTIVITY_STORES = [...SESSION_STORES, boardsStore, turnEndsStore] as const;

let cache: { deps: unknown[]; signals: ActivitySignals } | null = null;

/** Segnali dei workspace visibili, memoizzati sugli archivi: le righe condividono un solo calcolo per modifica. */
function computeSignals(): ActivitySignals {
  const deps = ACTIVITY_STORES.map((s) => s.getState());
  if (cache && shallowEqual(cache.deps, deps)) return cache.signals;
  const signals = activitySignals({
    workspaces: visibleWorkspaces(workspacesStore.getState()),
    boards: boardsStore.getState().boards,
    sessions: computeSessions(),
    turnEnds: turnEndsStore.getState(),
  });
  cache = { deps, signals };
  return signals;
}

/** Segnali di attività di tutti i workspace visibili (stesso oggetto finché non ne cambia uno). */
export function useActivitySignals(): ActivitySignals {
  return useStores(ACTIVITY_STORES, computeSignals, sameSignals);
}

/** Segnale di un solo workspace: i cambiamenti degli altri non ridisegnano chi lo legge. */
export function useActivitySignal(workspaceId: string): ActivitySignal {
  const compute = useCallback(() => computeSignals()[workspaceId] ?? NO_ACTIVITY, [workspaceId]);
  return useStores(ACTIVITY_STORES, compute, shallowEqual);
}
