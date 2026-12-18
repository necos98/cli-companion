// L'avvio delle sessioni con la chat: finche' l'agente non e' pronto si manda lo schermo del suo
// terminale al backend, che dice se parte, se aspetta una risposta o se e' uscito. Chi vuole
// inviare un messaggio aspetta qui. Logica pura, con le dipendenze iniettate.

import type { ChatStartup } from "../bindings/ChatStartup.ts";
import type { StartupAnswer } from "../bindings/StartupAnswer.ts";

/** Fra due osservazioni di un avvio appena partito, o fermo su un dialogo. */
export const FAST_MS = 400;
/** Dopo tante osservazioni un avvio non e' piu' recente. */
const FAST_PROBES = 75;
const SLOW_MS = 2000;

/** Cio' che la chat mostra di un avvio; un avvio regolare non mostra nulla. */
export type StartupNotice = Extract<ChatStartup, { kind: "waiting" | "ended" }>;

export function startupNotice(phase: ChatStartup): StartupNotice | undefined {
  return phase.kind === "waiting" || phase.kind === "ended" ? phase : undefined;
}

/** L'agente e' fermo prima di cominciare la sessione. */
export const isStartupWaiting = (notice: StartupNotice | undefined): boolean => notice?.kind === "waiting";

/** Perche' un messaggio trattenuto non parte piu'. */
export class StartupAborted extends Error {
  readonly why: "cancelled" | "ended" | "closed";
  constructor(why: "cancelled" | "ended" | "closed", message: string) {
    super(message);
    this.why = why;
  }
}

export interface StartupMonitorDeps {
  /** Le righe del terminale dall'avvio; null se il terminale non e' montato. */
  screen: (tabId: string) => string[] | null;
  probe: (tabId: string, agentId: string, screen: string[]) => Promise<ChatStartup>;
  /** La chat del tab e' aperta: solo allora il backend sa se la sessione e' pronta. */
  chatOpen: (tabId: string) => boolean;
  publish: (tabId: string, notice: StartupNotice | undefined) => void;
  onError: (err: unknown) => void;
  /** Esegue `run` fra `ms`; ritorna come annullarlo. */
  later: (run: () => void, ms: number) => () => void;
}

interface Waiter {
  resolve: () => void;
  reject: (reason: StartupAborted) => void;
}

interface Watch {
  agentId: string;
  phase: ChatStartup;
  probes: number;
  /** Un hook dell'agente ha parlato: senza una chat aperta non c'e' altro da osservare. */
  spoke: boolean;
  failing: boolean;
  cancel: (() => void) | null;
  waiters: Set<Waiter>;
}

export function createStartupMonitor(deps: StartupMonitorDeps) {
  const watches = new Map<string, Watch>();

  const settle = (watch: Watch, run: (waiter: Waiter) => void) => {
    const waiters = [...watch.waiters];
    watch.waiters.clear();
    waiters.forEach(run);
  };

  const end = (tabId: string, watch: Watch) => {
    watch.cancel?.();
    watches.delete(tabId);
  };

  const apply = (tabId: string, watch: Watch, phase: ChatStartup) => {
    const notice = startupNotice(phase);
    const changed = JSON.stringify(startupNotice(watch.phase)) !== JSON.stringify(notice);
    watch.phase = phase;
    if (changed) deps.publish(tabId, notice);
    if (phase.kind === "ready") {
      end(tabId, watch);
      settle(watch, (waiter) => waiter.resolve());
    } else if (phase.kind === "ended") {
      settle(watch, (waiter) => waiter.reject(new StartupAborted("ended", phase.reason)));
    }
  };

  const observe = async (tabId: string, watch: Watch) => {
    watch.cancel = null;
    if (watch.spoke && !deps.chatOpen(tabId)) {
      apply(tabId, watch, { kind: "ready" });
      return;
    }
    const screen = deps.screen(tabId);
    if (screen !== null) {
      watch.probes += 1;
      try {
        const phase = await deps.probe(tabId, watch.agentId, screen);
        if (watches.get(tabId) !== watch) return;
        watch.failing = false;
        apply(tabId, watch, phase);
      } catch (err) {
        if (watches.get(tabId) !== watch) return;
        // Un solo avviso per una serie di errori uguali: si riprova comunque.
        if (!watch.failing) deps.onError(err);
        watch.failing = true;
      }
    }
    if (watches.get(tabId) === watch) schedule(tabId, watch);
  };

  const schedule = (tabId: string, watch: Watch) => {
    const recent = watch.probes < FAST_PROBES && watch.phase.kind !== "ended";
    const fast = recent || watch.phase.kind === "waiting" || watch.waiters.size > 0;
    watch.cancel = deps.later(() => void observe(tabId, watch), fast ? FAST_MS : SLOW_MS);
  };

  return {
    /** L'agente `agentId` e' stato lanciato nel terminale del tab. Idempotente. */
    watch(tabId: string, agentId: string): void {
      if (watches.has(tabId)) return;
      const watch: Watch = {
        agentId,
        phase: { kind: "starting" },
        probes: 0,
        spoke: false,
        failing: false,
        cancel: null,
        waiters: new Set(),
      };
      watches.set(tabId, watch);
      schedule(tabId, watch);
    },

    /** Un hook dell'agente del tab: cio' che si vedeva prima non vale piu'. */
    agentSpoke(tabId: string): void {
      const watch = watches.get(tabId);
      if (!watch) return;
      watch.spoke = true;
      apply(tabId, watch, { kind: "starting" });
      if (watch.cancel === null) return; // Un'osservazione e' in corso: riparte da sola.
      watch.cancel();
      schedule(tabId, watch);
    },

    /** L'avvio del tab e' ancora in corso. */
    isStarting: (tabId: string): boolean => watches.has(tabId),

    /**
     * Si risolve quando la sessione accetta messaggi (subito, se non c'e' un avvio in corso).
     * Si rifiuta con `StartupAborted` se l'agente esce, il tab si chiude o `signal` annulla.
     */
    ready(tabId: string, signal: AbortSignal): Promise<void> {
      const watch = watches.get(tabId);
      const cancelled = () => new StartupAborted("cancelled", "Invio annullato.");
      if (signal.aborted) return Promise.reject(cancelled());
      if (!watch) return Promise.resolve();
      if (watch.phase.kind === "ended") return Promise.reject(new StartupAborted("ended", watch.phase.reason));
      return new Promise((resolve, reject) => {
        const onAbort = () => {
          watch.waiters.delete(waiter);
          reject(cancelled());
        };
        const waiter: Waiter = {
          resolve: () => {
            signal.removeEventListener("abort", onAbort);
            resolve();
          },
          reject: (reason) => {
            signal.removeEventListener("abort", onAbort);
            reject(reason);
          },
        };
        watch.waiters.add(waiter);
        signal.addEventListener("abort", onAbort, { once: true });
      });
    },

    /** Tab chiuso. */
    forget(tabId: string): void {
      const watch = watches.get(tabId);
      if (!watch) return;
      end(tabId, watch);
      settle(watch, (waiter) => waiter.reject(new StartupAborted("closed", "Il tab è stato chiuso.")));
    },
  };
}

// ---------------------------------------------------------------------------
// Risposta a un dialogo
// ---------------------------------------------------------------------------

/** Ogni quanto si rilegge lo schermo dopo aver spostato la selezione. */
const REDRAW_POLL_MS = 50;
/** Entro quanto il dialogo si ridisegna. */
const REDRAW_POLLS = 40;
/** Spostamenti al massimo: un dialogo di avvio ha poche voci. */
const MAX_STEPS = 12;

export interface AnswerDeps {
  screen: () => string[] | null;
  /** Un passo: sposta la selezione di uno, o conferma se e' gia' sulla voce. */
  step: (screen: string[]) => Promise<StartupAnswer>;
  wait: (ms: number) => Promise<void>;
}

const UNANSWERED = "Non riesco a dare la risposta da qui: rispondi nel terminale.";

/**
 * Da' una risposta al dialogo: un tasto alla volta, e il successivo solo quando lo schermo mostra
 * l'effetto del precedente ed e' di nuovo fermo. Un secondo tasto dato alla cieca potrebbe
 * confermare la voce sbagliata.
 */
export async function answerStartupDialog(deps: AnswerDeps): Promise<void> {
  let screen = deps.screen();
  for (let steps = 0; screen !== null && steps < MAX_STEPS; steps += 1) {
    if ((await deps.step(screen)) === "confirmed") return;
    screen = await redrawn(deps, screen);
  }
  throw new Error(UNANSWERED);
}

/** Lo schermo cambiato rispetto a `before` e uguale per due letture di fila; null se non cambia. */
async function redrawn(deps: AnswerDeps, before: string[]): Promise<string[] | null> {
  const old = before.join("\n");
  let last = old;
  for (let polls = 0; polls < REDRAW_POLLS; polls += 1) {
    await deps.wait(REDRAW_POLL_MS);
    const screen = deps.screen();
    if (screen === null) return null;
    const now = screen.join("\n");
    if (now !== old && now === last) return screen;
    last = now;
  }
  return null;
}
