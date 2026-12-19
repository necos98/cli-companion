// Le domande dell'agente nella chat, logica pura: la bozza della risposta, quando si può
// inviare, come si leggono stato e risposta data. La validazione vera è del backend, che
// ricontrolla ogni risposta: qui si dice solo cosa manca. Anche la domanda di un worker
// passa di qui, come un campo solo.

import type { ChatFeatures } from "../bindings/ChatFeatures.ts";
import type { ChatItem } from "../bindings/ChatItem.ts";
import type { QuestionAnswer } from "../bindings/QuestionAnswer.ts";
import type { QuestionField } from "../bindings/QuestionField.ts";
import type { QuestionReply } from "../bindings/QuestionReply.ts";
import type { QuestionRequest } from "../bindings/QuestionRequest.ts";
import type { TaskQuestion } from "../bindings/TaskQuestion.ts";
import type { TaskView } from "../bindings/TaskView.ts";

export type QuestionItem = Extract<ChatItem, { kind: "question" }>;

/** La risposta a un campo mentre la si prepara. */
export interface FieldDraft {
  /** `value` delle opzioni scelte. */
  selected: readonly string[];
  /** In una scelta: si risponde (anche) con il testo scritto. */
  other: boolean;
  /** Resta anche se si passa a un'opzione: chi torna indietro non riscrive. */
  text: string;
}

/** Le risposte in preparazione, per `key` del campo. */
export type QuestionDraft = Readonly<Record<string, FieldDraft>>;

const EMPTY_FIELD: FieldDraft = { selected: [], other: false, text: "" };

/** La bozza di un campo, o il valore che l'agente propone. */
export function fieldDraft(draft: QuestionDraft, field: QuestionField): FieldDraft {
  // La chiave la sceglie l'agente: `constructor` non deve trovare un membro di Object.
  if (Object.prototype.hasOwnProperty.call(draft, field.key)) return draft[field.key];
  if (field.initial === null) return EMPTY_FIELD;
  return field.input.kind === "choice"
    ? { ...EMPTY_FIELD, selected: [field.initial] }
    : { ...EMPTY_FIELD, text: field.initial };
}

const allowsMany = (field: QuestionField) => field.input.kind === "choice" && field.input.multiple;

/** Un'opzione scelta: in una scelta multipla si aggiunge o si toglie, altrimenti è la sola. */
export function chooseOption(field: QuestionField, current: FieldDraft, value: string): FieldDraft {
  if (!allowsMany(field)) return { ...current, selected: [value], other: false };
  const selected = current.selected.includes(value)
    ? current.selected.filter((v) => v !== value)
    : [...current.selected, value];
  return { ...current, selected };
}

/** Si risponde con un testo: in una scelta singola al posto delle opzioni. */
export function chooseOther(field: QuestionField, current: FieldDraft): FieldDraft {
  if (allowsMany(field)) return { ...current, other: !current.other };
  return { ...current, selected: [], other: true };
}

/** Nessuna risposta a un campo facoltativo. */
export const chooseNothing = (current: FieldDraft): FieldDraft => ({ ...current, selected: [], other: false });

/** La risposta pronta da inviare; null se il campo è vuoto. */
export function fieldAnswer(field: QuestionField, current: FieldDraft): QuestionAnswer | null {
  const usesText = field.input.kind !== "choice" || current.other;
  const text = usesText && current.text.trim() !== "" ? current.text : null;
  if (current.selected.length === 0 && text === null) return null;
  return { key: field.key, selected: [...current.selected], text };
}

/** Il nome breve di un campo. */
export const fieldName = (field: QuestionField): string => field.title ?? field.prompt;

/** Il testo libero è scelto ma non scritto: inviare adesso perderebbe quella scelta. */
const isHalfWritten = (field: QuestionField, current: FieldDraft) =>
  field.input.kind === "choice" && current.other && current.text.trim() === "";

/** Il primo campo a cui manca la risposta; null se si può inviare. */
export function missingField(request: QuestionRequest, draft: QuestionDraft): QuestionField | null {
  const isMissing = (field: QuestionField) => {
    const current = fieldDraft(draft, field);
    const required = field.required || request.ask === "questions";
    return isHalfWritten(field, current) || (required && fieldAnswer(field, current) === null);
  };
  return request.fields.find(isMissing) ?? null;
}

export function draftReply(request: QuestionRequest, draft: QuestionDraft): QuestionReply {
  const answers = request.fields.map((field) => fieldAnswer(field, fieldDraft(draft, field)));
  return { kind: "answer", answers: answers.filter((answer) => answer !== null) };
}

/** Una risposta in parole: le etichette scelte e il testo. */
export function answerText(field: QuestionField, answer: QuestionAnswer | undefined): string {
  if (!answer) return "Nessuna risposta";
  if (field.secret) return "Inviata, non conservata";
  const options = field.input.kind === "choice" ? field.input.options : [];
  const labels = options.filter((option) => answer.selected.includes(option.value)).map((option) => option.label);
  return [...labels, ...(answer.text === null ? [] : [answer.text])].join(" · ");
}

/** Alla domanda si risponde dalla chat, adesso. */
export function canAnswerQuestion(item: ChatItem, features: ChatFeatures | null): item is QuestionItem {
  return item.kind === "question" && item.state.kind === "open" && features?.question_reply === true;
}

/** La prima domanda a cui rispondere dalla chat. */
export function answerableQuestion(items: Iterable<ChatItem>, features: ChatFeatures | null): QuestionItem | null {
  for (const item of items) if (canAnswerQuestion(item, features)) return item;
  return null;
}

/**
 * L'ultimo scambio si è fermato su una domanda a cui si risponde solo nel terminale. Una di uno
 * scambio già passato non aspetta più nulla, anche se la sua scheda è rimasta così.
 */
export function hasTerminalQuestion(order: readonly string[], byId: Readonly<Record<string, ChatItem>>): boolean {
  for (let at = order.length - 1; at >= 0; at--) {
    const item = byId[order[at]];
    if (item.kind === "question" && item.state.kind === "in-terminal") return true;
    if (item.kind === "user" || item.kind === "turn-end") return false;
  }
  return false;
}

/** Che cosa chiede l'agente, come intestazione della scheda; `settled`: non aspetta più una risposta. */
export function questionHeading(request: QuestionRequest, settled = false): string {
  switch (request.ask) {
    case "plan":
      return settled ? "Piano" : "Piano da approvare";
    case "form":
      return request.source ? `Richiesta di ${request.source}` : "Richiesta di dati";
    case "questions":
      return request.fields.length > 1 ? `${request.fields.length} domande` : "Domanda";
  }
}

const ANNOUNCED_MAX = 160;

const brief = (text: string) => (text.length > ANNOUNCED_MAX ? `${text.slice(0, ANNOUNCED_MAX)}…` : text);

/** L'annuncio di una domanda nuova per i lettori di schermo: breve, il resto è nella scheda. */
export function questionAnnouncement(request: QuestionRequest): string {
  const heading = questionHeading(request);
  const first = request.ask === "questions" ? request.fields[0]?.prompt : request.ask === "form" ? request.body : null;
  if (!first) return `L'agente aspetta una risposta. ${heading}.`;
  return `L'agente aspetta una risposta. ${heading}: ${brief(first)}`;
}

export const workerAnnouncement = (question: Pick<TaskQuestion, "text">): string =>
  `Il worker aspetta una risposta: ${brief(question.text)}`;

/** Come `workerAnnouncement`, per il worker di un'altra sessione: dice di quale task è. */
export const proposedAnnouncement = ({ task, question }: AskingTask): string =>
  `Il worker di «${brief(task.title)}» aspetta una risposta: ${brief(question.text)}`;

/** Quante domande aspettano, dei worker nati dalle proposte di una chat. */
export const proposedHeading = (count: number): string =>
  count === 1 ? "1 domanda di un worker" : `${count} domande dei worker`;

/** Com'è finita una domanda non più aperta; null se aspetta ancora una risposta dalla chat. */
export function questionOutcome(item: QuestionItem): string | null {
  switch (item.state.kind) {
    case "open":
      return null;
    case "in-terminal":
      return "Da rispondere nel terminale";
    case "expired":
      return "Non più in attesa di una risposta";
    case "answered":
      return replyLabel(item.request, item.state.reply);
  }
}

function replyLabel(request: QuestionRequest, reply: QuestionReply): string {
  if (reply.kind === "cancel") return "Annullata";
  if (request.ask === "plan") return reply.kind === "answer" ? "Piano approvato" : "Rimandato indietro";
  return reply.kind === "answer" ? "Risposta inviata" : "Rifiutata";
}

/** Un task in corso con una domanda del suo worker. */
export interface AskingTask {
  task: TaskView;
  question: TaskQuestion;
}

/** Distingue una domanda dalle altre del workspace. */
export const askingKey = ({ task, question }: AskingTask): string => `${task.id}:${question.id}`;

/** Fra le domande `next` ce n'è una che in `previous` non c'era. */
export function hasNewQuestion(previous: readonly AskingTask[], next: readonly AskingTask[]): boolean {
  const known = new Set(previous.map(askingKey));
  return next.some((asking) => !known.has(askingKey(asking)));
}

/** I task in corso che aspettano una risposta, con la loro domanda. */
export function askingTasks(tasks: readonly TaskView[]): AskingTask[] {
  return tasks.flatMap((task) =>
    task.status === "running" && task.question ? [{ task, question: task.question }] : [],
  );
}

/** La domanda in sospeso del worker che lavora nel tab. */
export function workerQuestion(tasks: readonly TaskView[], tabId: string): AskingTask | null {
  return askingTasks(tasks).find(({ task }) => task.session === tabId) ?? null;
}

/** La domanda di un worker (testo e risposte suggerite) come richiesta a cui rispondere. */
export function workerQuestionRequest(question: Pick<TaskQuestion, "text" | "options">): QuestionRequest {
  const options = (question.options ?? []).map((label, at) => ({
    value: String(at),
    label,
    description: null,
    preview: null,
  }));
  const field: QuestionField = {
    key: "answer",
    title: null,
    prompt: question.text,
    input:
      options.length > 0
        ? { kind: "choice", options, multiple: false, free_text: true }
        : { kind: "text", min_length: null, max_length: null, format: null },
    required: true,
    secret: false,
    initial: null,
  };
  return { ask: "questions", call: null, source: null, body: null, fields: [field] };
}
