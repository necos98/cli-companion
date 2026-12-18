import { errorMessage, report } from "../../lib/errors";
import { api } from "../../lib/tauri";
import type { QuestionReply } from "../../lib/tauri";
import { runtimeStore } from "../../stores/tabRuntime";

// L'esito di una risposta si legge nella scheda della domanda: l'errore torna a chi ha chiamato.

/** Risponde a una domanda della chat. Ritorna l'errore da mostrare, null se la risposta è arrivata. */
export async function replyChatQuestion(
  tabId: string,
  questionId: string,
  reply: QuestionReply,
): Promise<string | null> {
  try {
    await api.chatReplyQuestion(tabId, questionId, reply);
  } catch (e) {
    return errorMessage(e);
  }
  // Come la risposta al dialogo nel terminale: l'agente riprende a lavorare.
  runtimeStore.userInput(tabId, true);
  return null;
}

/** Lascia la domanda al dialogo dell'agente nel terminale. Ritorna false se non aspettava più. */
export async function questionToTerminal(tabId: string, questionId: string): Promise<boolean> {
  try {
    await api.chatQuestionToTerminal(tabId, questionId);
    return true;
  } catch (e) {
    report("domanda al terminale", e, { notify: true });
    return false;
  }
}

/** Risponde alla domanda di un worker. Ritorna l'errore da mostrare, null se la risposta è consegnata. */
export async function answerWorkerQuestion(
  workspaceId: string,
  taskId: string,
  questionId: string,
  text: string,
): Promise<string | null> {
  try {
    await api.taskAnswer(workspaceId, taskId, questionId, text);
    return null;
  } catch (e) {
    return errorMessage(e);
  }
}
