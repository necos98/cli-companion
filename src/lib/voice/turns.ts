// I turni dell'utente come li sente il motore, in ordine: si aprono con `heard` e finiscono con `dropped`, con `reset`,
// o con `closed` e poi `text` (`protocol.rs`). Il testo di uno può arrivare quando il successivo è già cominciato: ognuno
// tiene i suoi dati finché non finisce. Puro.

/** Ciò che l'utente sta dicendo, o ha appena detto. */
export interface Turn {
  /** Cominciato sopra la voce dell'assistente. */
  over: boolean;
  /** Quando ha smesso di parlare; `null`: sta ancora parlando. */
  endedAt: number | null;
  /** Detto prima di una correzione: non conta più, si aspetta solo che il motore lo finisca. */
  discarded: boolean;
}

export function createTurns() {
  /** I primi aspettano il testo; solo l'ultimo può essere aperto. */
  let turns: Turn[] = [];
  /** Volte in cui l'ascolto è ripartito e il motore non l'ha ancora detto. */
  let resets = 0;
  /** Di queste, quante devono passare perché ciò che si sente sia detto dopo la correzione. */
  let stale = 0;
  /** Tasti rilasciati a cui il motore non ha ancora risposto. */
  let releases = 0;

  const openTurn = (): Turn | null => turns.find((turn) => turn.endedAt === null) ?? null;
  const dropOpen = (): void => void (turns = turns.filter((turn) => turn.endedAt !== null));
  const counting = (): Turn[] => turns.filter((turn) => !turn.discarded);

  function answered(): void {
    if (stale === 0 && releases > 0) releases -= 1;
  }

  return {
    heard(over: boolean): void {
      turns.push({ over, endedAt: null, discarded: stale > 0 });
    },
    dropped(): void {
      dropOpen();
      answered();
    },
    /** L'utente ha smesso di parlare. Dice se il turno conta ancora. */
    ended(at: number): boolean {
      let turn = openTurn();
      if (!turn) {
        // Non si sa quando è cominciato: come se fosse sopra la voce, così non conferma nulla.
        turn = { over: true, endedAt: null, discarded: stale > 0 };
        turns.push(turn);
      }
      turn.endedAt = at;
      answered();
      return !turn.discarded;
    },
    /** È arrivato il testo del turno più vecchio; `null`: non conta più. */
    transcribed(): Turn | null {
      const turn = turns.shift();
      return turn && !turn.discarded ? turn : null;
    },
    /** L'ascolto riparte: il motore butterà il turno aperto, e risponderà. */
    resetSent(): void {
      resets += 1;
    },
    resetDone(): void {
      dropOpen();
      resets = Math.max(0, resets - 1);
      stale = Math.max(0, stale - 1);
    },
    /** L'utente ha rilasciato il tasto: il motore dirà cosa ha sentito. */
    released(): void {
      releases += 1;
    },
    /** Ciò che si è detto fin qui non conta più, anche se il motore non l'ha ancora detto. */
    discard(): void {
      for (const turn of turns) turn.discarded = true;
      stale = resets;
      releases = 0;
    },
    /** C'è un turno che conta, aperto o in attesa del testo. */
    busy: (): boolean => counting().length > 0,
    /** L'utente sta parlando e il motore lo sta sentendo. */
    hearing: (): boolean => resets === 0 && openTurn() !== null,
    /** L'utente ha finito e si aspetta il testo. */
    transcribing: (): boolean =>
      releases > 0 || (counting().length > 0 && counting().every((turn) => turn.endedAt !== null)),
    /** Il turno aperto conta ancora. */
    speaking: (): boolean => counting().some((turn) => turn.endedAt === null),
  };
}

export type Turns = ReturnType<typeof createTurns>;
