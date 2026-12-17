import type { AgentBot } from "../bindings/AgentBot.ts";
import type { ComposerDraft } from "./chatDrafts.ts";
export function resetRoleOverrides(d: ComposerDraft): ComposerDraft {
  return { ...d, model: null, effort: null, mode: undefined };
}
export function roleSuggestions(role: AgentBot | undefined): [string, string][] {
  const skill = role?.skill;
  const options: Record<string, string[]> = {
    "project-manager": ["Pianifica una release", "Analizza il backlog", "Proponi le prossime milestone"],
    "task-intake": ["Crea attività dalle mie richieste", "Scomponi una richiesta", "Organizza i task per priorità"],
    "code-research": ["Analizza la fattibilità", "Individua le dipendenze", "Studia l'architettura"],
    "bug-fix": ["Analizza un errore", "Individua regressioni", "Correggi un bug"],
  };
  const prompts = skill?.kind === "plugin" ? options[skill.id] : undefined;
  if (prompts) return prompts.map((x) => [x, x]);
  if (role)
    return [
      ["Come puoi aiutarmi?", "Cosa puoi fare in questo progetto nel ruolo di " + role.name + "?"],
      [
        "Suggerisci il prossimo passo",
        "Suggerisci il prossimo passo per questo progetto nel ruolo di " + role.name + ".",
      ],
    ];
  return [
    ["Spiegami il progetto", "Spiegami com'è organizzato questo progetto"],
    ["Correggi i test che falliscono", "Trova e correggi i test che falliscono"],
    ["Rivedi le modifiche", "Rivedi le modifiche non ancora committate"],
  ];
}
