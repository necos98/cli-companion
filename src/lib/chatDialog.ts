// Quando la chat deve aspettare un dialogo dell'agente, e dove si risponde. Se la chat scrive nel
// terminale lo dice il backend (`dialogOpen`): lo stato del tab si spegne al primo tasto, e non
// prova che il dialogo sia finito. Per gli altri agenti resta lo stato del tab.

export interface DialogInput {
  /** La chat scrive nel terminale dell'agente, quindi il backend segue i suoi dialoghi. */
  typesInTerminal: boolean;
  /** Il backend dice che un dialogo e' aperto, nel terminale o come scheda. */
  dialogOpen: boolean;
  /** Lo stato del tab: l'agente aspetta una risposta. */
  agentWaits: boolean;
  /** L'agente sta lavorando. */
  working: boolean;
  /** L'ultima domanda della conversazione si risponde solo nel terminale. */
  questionInTerminal: boolean;
  /** C'e' una scheda a cui rispondere nella chat. */
  answerHere: boolean;
  /** L'utente ha premuto tasti nel riquadro per rispondere. */
  answering: boolean;
}

export interface DialogState {
  /** Qualcosa si risponde solo nel terminale: il riquadro si apre, e resta finche' e' vero. */
  inTerminal: boolean;
  /** Non si invia: si aspetta una risposta nel terminale. */
  awaitingTerminal: boolean;
  /** Non si invia: si aspetta una risposta a una scheda della chat. */
  awaitingCard: boolean;
  /** L'utente ha scritto nel terminale e il dialogo risulta ancora aperto. */
  maybeAnswered: boolean;
}

export function dialogState(d: DialogInput): DialogState {
  if (d.typesInTerminal) {
    const inTerminal = d.dialogOpen && !d.answerHere;
    return {
      inTerminal,
      awaitingTerminal: inTerminal,
      awaitingCard: d.dialogOpen && d.answerHere,
      maybeAnswered: inTerminal && !d.agentWaits,
    };
  }
  // Non tutti gli agenti avvisano di una domanda: se il turno è in corso basta la sua scheda.
  const inTerminal = (d.agentWaits || (d.working && d.questionInTerminal)) && !d.answerHere;
  return { inTerminal, awaitingTerminal: inTerminal || d.answering, awaitingCard: false, maybeAnswered: false };
}
