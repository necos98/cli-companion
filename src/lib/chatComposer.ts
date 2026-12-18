// fase 4a: chat. Lo stato del composer, puro: quando si puo' scrivere e
// inviare, quando il bottone diventa Stop, e come si mostrano modalita',
// modello e ragionamento (con il motivo quando l'agente non li cambia a
// sessione aperta). Le stesse quattro modalita' delle impostazioni.

import type { ChatControl } from "../bindings/ChatControl.ts";
import type { ChatControls } from "../bindings/ChatControls.ts";
import type { EffortOption } from "../bindings/EffortOption.ts";
import type { ModelOption } from "../bindings/ModelOption.ts";
import type { PermissionMode } from "../bindings/PermissionMode.ts";
import type { ComposerAttachment } from "./chatAttachments.ts";

export interface ComposerInput {
  text: string;
  attachments: readonly ComposerAttachment[];
  /** La chat e' aperta e pronta. */
  ready: boolean;
  /** La sessione dell'agente e' finita. */
  closed: boolean;
  /** L'agente aspetta una risposta da dare nel terminale. */
  awaitingTerminal: boolean;
  /** Una domanda aspetta una risposta nella chat: un messaggio adesso non le risponderebbe. */
  awaitingReply: boolean;
  /** Un dialogo dell'agente aspetta la risposta a una scheda: il messaggio finirebbe li' dentro. */
  awaitingCard: boolean;
  /** L'agente sta lavorando. */
  working: boolean;
  /** Un invio e' in corso. */
  sending: boolean;
  /** Un dialogo dell'agente e' aperto: Stop e' una via d'uscita anche con un messaggio gia' scritto. */
  dialogOpen: boolean;
  /** L'agente si puo' interrompere dalla chat. */
  canInterrupt: boolean;
}

export interface ComposerState {
  /** Il campo non accetta testo. */
  readOnly: boolean;
  canSend: boolean;
  /** Al posto di Invia c'e' Stop: l'agente lavora e il composer e' vuoto, o un suo dialogo non lascia inviare. */
  showStop: boolean;
  /** Un allegato si sta ancora caricando: si aspetta prima di inviare. */
  uploading: boolean;
  /** Perche' non si puo' inviare; null se si puo'. */
  blockedReason: string | null;
}

/** Lo stato del composer dai suoi ingressi. */
export function composerState(c: ComposerInput): ComposerState {
  const blockedReason = c.closed
    ? "La sessione è terminata"
    : !c.ready
      ? "Apertura della chat…"
      : c.awaitingTerminal
        ? "L'agente aspetta una risposta nel terminale"
        : c.awaitingReply
          ? "Rispondi prima alla domanda qui sopra"
          : c.awaitingCard
            ? "Rispondi prima alla richiesta qui sopra"
            : null;
  // Con una risposta da dare si puo' preparare il messaggio: il campo non perde il fuoco.
  const readOnly = c.closed || !c.ready;
  const uploading = c.attachments.some((a) => a.status === "uploading");
  const ready = c.attachments.some((a) => a.status === "ready");
  const hasContent = c.text.trim() !== "" || ready;
  const empty = c.text.trim() === "" && c.attachments.length === 0;
  return {
    readOnly,
    canSend: blockedReason === null && !c.sending && !uploading && hasContent,
    showStop: c.canInterrupt && !c.closed && (c.dialogOpen || (c.working && empty)),
    uploading,
    blockedReason,
  };
}

export interface ModeOption {
  mode: PermissionMode;
  label: string;
  description: string;
  /** Senza conferme: si mostra in ambra. */
  full: boolean;
}

/** Le quattro modalita', dalla piu' restrittiva. */
export const MODE_OPTIONS: readonly ModeOption[] = [
  { mode: "plan", label: "Solo lettura", description: "Legge e propone, non modifica nulla", full: false },
  {
    mode: "default",
    label: "Chiede per le modifiche",
    description: "Ogni modifica e comando chiede conferma",
    full: false,
  },
  {
    mode: "accept-edits",
    label: "Modifica file",
    description: "Modifica liberamente, chiede per i comandi",
    full: false,
  },
  { mode: "bypass", label: "Accesso completo", description: "Nessuna conferma", full: true },
];

export function modeOption(mode: PermissionMode): ModeOption {
  return MODE_OPTIONS.find((o) => o.mode === mode) ?? MODE_OPTIONS[1];
}

/** La modalita' della sessione: quella del workspace per un worker, quella fissata dall'agente per un tab interattivo. */
export function sessionMode(
  isWorker: boolean,
  workerPermission: PermissionMode | null | undefined,
  interactiveMode: PermissionMode | null | undefined,
): PermissionMode | null {
  return (isWorker ? workerPermission : interactiveMode) ?? null;
}

/** Le etichette dei livelli piu' comuni; un livello che l'agente aggiunge si mostra con il suo nome. */
const EFFORT_LABELS: Readonly<Record<string, string>> = {
  off: "Spento",
  none: "Nessuno",
  minimal: "Minimo",
  low: "Basso",
  medium: "Medio",
  high: "Alto",
  xhigh: "Molto alto",
  max: "Massimo",
  ultra: "Ultra",
  persistent: "Persistente",
};

export function effortLabel(effort: string): string {
  return EFFORT_LABELS[effort] ?? effort;
}

/** Il nome del modello scelto (o "Modello predefinito" se non se ne e' scelto uno). */
export function modelLabel(
  models: readonly Pick<ModelOption, "id" | "label">[],
  chosen: string | null | undefined,
): string {
  if (!chosen) return "Modello predefinito";
  return models.find((m) => m.id === chosen)?.label ?? chosen;
}

/** I livelli di ragionamento da offrire per un modello, con quello predefinito del modello. */
export interface EffortChoices {
  levels: readonly EffortOption[];
  /** Il livello che il modello usa se non se ne sceglie uno; null se non lo dice. */
  defaultLevel: string | null;
}

/**
 * Solo i livelli che il modello supporta: i suoi se li dichiara, altrimenti
 * quelli dell'agente (anche quando non e' scelto nessun modello dell'elenco).
 */
export function effortChoices(
  controls: Pick<ChatControls, "models" | "effort_levels"> | null | undefined,
  model: string | null | undefined,
): EffortChoices {
  const agentLevels = controls?.effort_levels ?? [];
  const known = model ? controls?.models.find((m) => m.id === model) : undefined;
  if (!known) return { levels: agentLevels, defaultLevel: null };
  const levels = known.efforts.length > 0 ? known.efforts : agentLevels;
  const defaultLevel = known.default_effort;
  return { levels, defaultLevel: levels.some((l) => l.id === defaultLevel) ? defaultLevel : null };
}

/** Il livello scelto se il modello lo supporta, altrimenti nessuno (resta quello predefinito del modello). */
export function supportedEffort(choices: EffortChoices, effort: string | null | undefined): string | null {
  return effort && choices.levels.some((l) => l.id === effort) ? effort : null;
}

/** Un controllo del composer: attivo o disattivato, con il tooltip che spiega perche'. */
export function controlState(
  control: ChatControl | null | undefined,
  idleTitle: string,
  blockedReason: string | null,
): { disabled: boolean; title: string } {
  if (!control) return { disabled: true, title: "Lettura delle capacità dell'agente…" };
  if (!control.live) return { disabled: true, title: control.reason ?? idleTitle };
  if (blockedReason) return { disabled: true, title: blockedReason };
  return { disabled: false, title: idleTitle };
}

/** Testo del segnaposto del campo. */
export function composerPlaceholder(agentName: string, workerTaskTitle: string | null): string {
  return workerTaskTitle
    ? "Scrivi al worker del task: il task continua"
    : `Scrivi a ${agentName}. @ per i file, / per i comandi`;
}
