// Le proposte di task che l'app annuncia da sola durante una conversazione a voce: quali, in che ordine, una volta sola.
// Il momento lo sceglie la conversazione; la richiesta la apre il backend, che rilegge la proposta vera. Puro.

import type { BoardView } from "../../bindings/BoardView.ts";

/** Una proposta di task da decidere. */
export interface WaitingProposal {
  workspaceId: string;
  id: string;
  /** Quando è arrivata (ms). */
  createdAt: number;
}

export interface AnnouncementsDeps {
  /** Le proposte da decidere adesso, dei soli workspace visibili. */
  proposals: () => readonly WaitingProposal[];
  /** Quando è cominciata la conversazione, con l'orologio di `createdAt`. */
  startedAt: number;
  /**
   * Apre la richiesta di accettare la proposta, se è ancora da decidere. Si risolve quando la richiesta è già fra gli
   * elementi della conversazione.
   */
  announce: (proposal: WaitingProposal) => Promise<void>;
  onError: (scope: string, error: unknown) => void;
}

const keyOf = ({ workspaceId, id }: WaitingProposal): string => `${workspaceId}\n${id}`;

/** Le proposte in attesa nelle code di `workspaces`. */
export const waitingProposals = (
  boards: Readonly<Record<string, Pick<BoardView, "proposals">>>,
  workspaces: readonly { id: string }[],
): WaitingProposal[] =>
  workspaces.flatMap(({ id: workspaceId }) =>
    (boards[workspaceId]?.proposals ?? []).map(({ id, created_at: createdAt }) => ({ workspaceId, id, createdAt })),
  );

/** `onSettled`: l'ultimo annuncio si è aperto, o non si è potuto aprire. */
export function createAnnouncements(deps: AnnouncementsDeps, onSettled: () => void) {
  /** Già annunciate, o in attesa da prima che la conversazione cominciasse. */
  const known = new Set(deps.proposals().map(keyOf));
  let opening = false;

  // Una coda può essere caricata tardi: conta quando la proposta è nata, non quando la si vede.
  const isNew = (proposal: WaitingProposal): boolean =>
    proposal.createdAt >= deps.startedAt && !known.has(keyOf(proposal));

  return {
    /** È un momento libero: annuncia la più vecchia delle proposte nuove, se ce n'è una. */
    openNext(): void {
      if (opening) return;
      const [next] = deps
        .proposals()
        .filter(isNew)
        .sort((a, b) => a.createdAt - b.createdAt);
      if (!next) return;
      // Anche se non riesce: riprovare a ogni momento libero ripeterebbe lo stesso errore.
      known.add(keyOf(next));
      opening = true;
      deps
        .announce(next)
        .catch((e: unknown) => deps.onError("annuncio di una proposta", e))
        .finally(() => {
          opening = false;
          onSettled();
        });
    },
  };
}
