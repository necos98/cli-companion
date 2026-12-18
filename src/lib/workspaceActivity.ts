// Attività di un workspace: ci si sta lavorando, ha appena finito, ha finito in giornata. La regola è unica per
// sidebar, Home e filtro. Pura: l'ora la passa chi chiama, così i "segnali" (che cambiano con gli eventi) restano
// separati dallo stato mostrato (che cambia anche solo col passare del tempo).

import { finishedAt, formatRelative } from "./board.ts";
import type { BoardView } from "./board.ts";
import type { StatusTone } from "./status.ts";
import { shallowEqual } from "./store.ts";

const MINUTE_MS = 60_000;
const HOUR_MS = 60 * MINUTE_MS;

/** Per quanto qualcosa è "appena finito" (pallino che pulsa). */
export const JUST_FINISHED_MS = 5 * MINUTE_MS;

/** Per quanto qualcosa è "finito da poco" (pallino giallo); poi nessun pallino. */
export const RECENTLY_FINISHED_MS = 24 * HOUR_MS;

/** Lo stato di attività di un workspace; senza stato non c'è pallino. */
export type ActivityState = "just-finished" | "working" | "recently-finished";

/** Da cosa si ricava lo stato, senza l'ora: cambia solo quando succede qualcosa. */
export interface ActivitySignal {
  /** Almeno un task in corso, o una sessione che lavora o aspetta l'utente. */
  working: boolean;
  /** Ultima fine di un task o del turno di un agente (ms). */
  finishedAt: number | null;
}

export type ActivitySignals = Readonly<Record<string, ActivitySignal>>;

export const NO_ACTIVITY: ActivitySignal = { working: false, finishedAt: null };

export interface ActivitySources {
  workspaces: readonly { id: string }[];
  boards: Readonly<Record<string, Pick<BoardView, "tasks">>>;
  sessions: readonly { workspaceId: string; tone: StatusTone }[];
  /** Ultimo turno concluso nelle sessioni manuali, per workspace (`stores/turnEnds.ts`). */
  turnEnds: Readonly<Record<string, number>>;
}

/** Una sessione che aspetta l'utente è lavoro in corso come una che lavora. */
function isSessionWorking(tone: StatusTone): boolean {
  return tone === "run" || tone === "wait";
}

/** I segnali di ogni workspace. I task falliti non contano; una board non ancora caricata vale come vuota. */
export function activitySignals({ workspaces, boards, sessions, turnEnds }: ActivitySources): ActivitySignals {
  const busy = new Set(sessions.filter((s) => isSessionWorking(s.tone)).map((s) => s.workspaceId));
  return Object.fromEntries(
    workspaces.map(({ id }) => {
      let working = busy.has(id);
      let last = turnEnds[id] ?? null;
      for (const task of boards[id]?.tasks ?? []) {
        if (task.status === "running") working = true;
        else if (task.status === "done") last = Math.max(last ?? -Infinity, finishedAt(task));
      }
      return [id, { working, finishedAt: last }];
    }),
  );
}

/** Stessi segnali? (per non ridisegnare gli elenchi quando non cambia nulla) */
export function sameSignals(a: ActivitySignals, b: ActivitySignals): boolean {
  const ids = Object.keys(a);
  return ids.length === Object.keys(b).length && ids.every((id) => shallowEqual(a[id], b[id]));
}

/**
 * Lo stato da mostrare. Vince la prima condizione vera: appena finito (anche se intanto si lavora ad altro), al
 * lavoro, finito da poco. Una fine successiva a `now` (l'orologio dell'interfaccia va a scatti) è appena avvenuta.
 */
export function activityState(signal: ActivitySignal, now: number): ActivityState | null {
  const age = signal.finishedAt === null ? Infinity : now - signal.finishedAt;
  if (age < JUST_FINISHED_MS) return "just-finished";
  if (signal.working) return "working";
  return age < RECENTLY_FINISHED_MS ? "recently-finished" : null;
}

export interface WorkspaceActivity {
  state: ActivityState;
  /** "Al lavoro", "Finito 2 min fa", "Finito 3 h fa". */
  label: string;
}

/** Stato e parole del pallino di un workspace; `null` = nessun pallino. */
export function workspaceActivity(signal: ActivitySignal, now: number): WorkspaceActivity | null {
  const state = activityState(signal, now);
  if (state === null) return null;
  if (state === "working" || signal.finishedAt === null) return { state, label: "Al lavoro" };
  return { state, label: `Finito ${formatRelative(signal.finishedAt, now)}` };
}

/** Le voci della legenda, nell'ordine in cui la regola le valuta. */
export const ACTIVITY_LEGEND: readonly { state: ActivityState; word: string; hint: string }[] = [
  {
    state: "just-finished",
    word: "Appena finito",
    hint: `un task o un agente ha finito negli ultimi ${JUST_FINISHED_MS / MINUTE_MS} minuti`,
  },
  { state: "working", word: "Al lavoro", hint: "c'è un task in corso o una sessione attiva" },
  {
    state: "recently-finished",
    word: "Finito da poco",
    hint: `un task o un agente ha finito nelle ultime ${RECENTLY_FINISHED_MS / HOUR_MS} ore`,
  },
];
