// Come si legge la decisione su una proposta di task. È la sola richiesta che si conferma a voce senza averne sentito
// tutto il contenuto: bastano azione, progetto, numero, titoli e sintesi, e la voce dice dove sono le specifiche. Quali
// richieste si leggono così lo decide il backend (`proposed_tasks`). Puro.

import type { AssistantProposedTask } from "../../bindings/AssistantProposedTask.ts";
import type { AssistantRequest } from "../../bindings/AssistantRequest.ts";
import { splitSentences } from "./sentences.ts";
import { speakable, toSpeech } from "./speakable.ts";

export const SPECS_IN_PANEL = "Le specifiche complete sono nel pannello Task.";

const STOPPED_RE = /[.!?…]$/;
const sentencesOf = (text: string): string[] =>
  splitSentences(STOPPED_RE.test(text) ? text : `${text}.`, 0, true).sentences;

/** Le frasi da leggere, senza l'invito finale; `whole`: azione, progetto e titoli si dicono tutti per intero. */
export function proposalReading(
  { title, recipient }: Pick<AssistantRequest, "title" | "recipient">,
  tasks: readonly AssistantProposedTask[],
) {
  const action = toSpeech(title);
  const project = toSpeech(recipient);
  const titles = tasks.map((task) => toSpeech(task.title));
  // Testi scritti da agenti: ognuno si prepara da solo e ha il suo numero, così nessuno ne nasconde un altro.
  const spokenTasks = tasks.flatMap((task, index) => {
    const label = tasks.length === 1 ? "Titolo" : `Task ${index + 1} di ${tasks.length}`;
    const summary = speakable(task.summary ?? "");
    return [
      ...sentencesOf(`${label}: ${titles[index].text || "non si può leggere"}`),
      ...(summary === "" ? [] : sentencesOf(`Sintesi: ${summary}`)),
    ];
  });
  return {
    sentences: [
      "Da confermare.",
      ...(action.text === "" ? [] : sentencesOf(action.text)),
      ...(project.text === "" ? [] : sentencesOf(`Progetto: ${project.text}`)),
      tasks.length === 1 ? "Un task." : `${tasks.length} task.`,
      ...spokenTasks,
      SPECS_IN_PANEL,
    ],
    whole: [action, project, ...titles].every((part) => part.whole && part.text !== ""),
  };
}
