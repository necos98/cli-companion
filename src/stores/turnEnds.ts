// Ultimo turno concluso da un agente nelle sessioni manuali, per workspace. Le sessioni non lo registrano: qui
// resta in memoria anche dopo la chiusura della sessione e si perde al riavvio dell'app.

import { createStore } from "../lib/store.ts";

export type TurnEndsState = Readonly<Record<string, number>>;

const has = (s: TurnEndsState, id: string): boolean => Object.prototype.hasOwnProperty.call(s, id);

/**
 * L'evento dell'agente conclude un turno da ricordare? Nei tab dei worker no: lì conta l'esito del task, che può
 * essere fallito.
 */
export function endsManualTurn(event: string, automated: boolean | undefined): boolean {
  return event === "finished" && automated !== true;
}

/** Registra la fine di un turno; una più vecchia di quella nota non la sostituisce. */
export function recorded(s: TurnEndsState, workspaceId: string, at: number): TurnEndsState {
  return has(s, workspaceId) && s[workspaceId] >= at ? s : { ...s, [workspaceId]: at };
}

/** Dimentica un workspace rimosso. */
export function forgotten(s: TurnEndsState, workspaceId: string): TurnEndsState {
  if (!has(s, workspaceId)) return s;
  const { [workspaceId]: _removed, ...rest } = s;
  return rest;
}

export function createTurnEndsStore() {
  const store = createStore<TurnEndsState>({});
  return {
    ...store,
    record: (workspaceId: string, at: number) => store.update((s) => recorded(s, workspaceId, at)),
    forget: (workspaceId: string) => store.update((s) => forgotten(s, workspaceId)),
  };
}

export const turnEndsStore = createTurnEndsStore();
