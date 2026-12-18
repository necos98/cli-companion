// Il percorso in cima all'area principale: dove si trova l'utente, con i pezzi cliccabili per risalire.
// Funzione pura a zero dipendenze, importabile dall'app e dai test.

import { TASKS_VIEWS } from "./taskViews.ts";
import type { TasksView } from "./taskViews.ts";

/** Dove porta un pezzo del percorso. */
export type CrumbTarget = "sessions" | "tasks" | "code";

export interface Crumb {
  label: string;
  /** Dove porta il clic; `null` = è il punto in cui ci si trova (l'ultimo pezzo). */
  target: CrumbTarget | null;
}

export interface CrumbsInput {
  view: "home" | "inbox" | "terminals" | "workspace";
  workspaceName: string | null;
  section: "sessions" | "tasks" | "code";
  /** Vista della sezione Task (Coda, Bacheca, Piano). */
  tasksView: TasksView;
  codeTab: "git" | "files";
  /** Titolo della sessione a fuoco; `null` = nessuna sessione aperta. */
  sessionTitle: string | null;
}

const CODE_LABEL = { git: "Git", files: "File" } as const;

const here = (label: string): Crumb => ({ label, target: null });

/**
 * Home · In attesa di te · Terminali · `<workspace> › Sessioni › <titolo>` · `<workspace> › Task › Coda` ·
 * `<workspace> › Codice › Git`. Ogni pezzo tranne l'ultimo risale di un livello.
 */
export function breadcrumbs(input: CrumbsInput): Crumb[] {
  if (input.view === "inbox") return [here("In attesa di te")];
  if (input.view === "terminals") return [here("Terminali")];
  if (input.view === "home" || input.workspaceName === null) return [here("Home")];
  const ws: Crumb = { label: input.workspaceName, target: "sessions" };
  if (input.section === "tasks") {
    const label = TASKS_VIEWS.find((v) => v.value === input.tasksView)?.label ?? "Coda";
    return [ws, { label: "Task", target: "tasks" }, here(label)];
  }
  if (input.section === "code") return [ws, { label: "Codice", target: "code" }, here(CODE_LABEL[input.codeTab])];
  return input.sessionTitle
    ? [ws, { label: "Sessioni", target: "sessions" }, here(input.sessionTitle)]
    : [ws, here("Sessioni")];
}
