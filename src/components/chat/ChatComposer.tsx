import { useEffect, useRef } from "react";
import type { ClipboardEvent, KeyboardEvent } from "react";
import {
  ArrowUp,
  AtSign,
  Brain,
  Cpu,
  Check,
  ChevronDown,
  FileUp,
  ImagePlus,
  Plus,
  ShieldCheck,
  Slash,
  Square,
} from "lucide-react";
import { interruptChat, sendChatMessage, setChatEffort, setChatMode, setChatModel } from "../../app/actions/chat";
import { formatSize, sendPayload } from "../../lib/chatAttachments";
import {
  MODE_OPTIONS,
  composerState,
  controlState,
  effortChoices,
  effortLabel,
  modeOption,
  modelLabel,
  supportedEffort,
} from "../../lib/chatComposer";
import type { ChatControls, ChatFeatures } from "../../lib/tauri";
import type { PermissionMode } from "../../bindings/PermissionMode";
import type { ChatSessionUsage } from "../../bindings/ChatSessionUsage";
import { paneHandles } from "../../lib/terminalScreen";
import { cn } from "../../lib/utils";
import { useStore } from "../../hooks/useStore";
import { chatSendsStore } from "../../stores/chatSends";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuTrigger,
} from "../ui/dropdown-menu";
import ChatRoleMenu, { useChatRole } from "./ChatRoleMenu";
import { resetRoleOverrides } from "../../lib/chatRoles";
import ChatAttachmentView from "./ChatAttachmentView";
import ChatUsageIndicator from "./ChatUsageIndicator";
import DictationButton from "./DictationButton";
import DictationStatusLine from "./DictationStatusLine";
import type { useComposerDraft } from "./useComposerDraft";
import { useDictationCaret, useDictationEscape } from "./useDictation";

type Draft = ReturnType<typeof useComposerDraft>;

interface Props {
  tabId: string;
  agentName: string;
  features: ChatFeatures | null;
  controls: ChatControls | null;
  draft: Draft;
  /** La chat e' aperta e pronta. */
  ready: boolean;
  closed: boolean;
  /** L'agente aspetta una risposta da dare nel terminale: si scrive ma non si invia. */
  awaitingTerminal: boolean;
  /** Una domanda aspetta una risposta nella chat: si scrive ma non si invia. */
  awaitingReply: boolean;
  /** Una richiesta aspetta la risposta alla sua scheda: si scrive ma non si invia. */
  awaitingCard: boolean;
  /** L'agente e' fermo su un dialogo: lo si puo' fermare. */
  dialogOpen: boolean;
  /** L'agente sta lavorando. */
  working: boolean;
  /** Il pannello riceve la tastiera: il campo prende il focus. */
  focused: boolean;
  placeholder: string;
  /** Modalita' della sessione, se nota. */
  mode: PermissionMode | null;
  prelaunch?: boolean;
  usage?: ChatSessionUsage | null;
}

const ROUND =
  "grid h-[30px] w-[30px] flex-none place-items-center rounded-full text-text-secondary hover:bg-surface-2 hover:text-foreground focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring disabled:pointer-events-none disabled:opacity-45";
const PILL =
  "inline-flex h-7 min-w-0 items-center gap-[5px] rounded-[14px] px-1 @[540px]:px-2 text-[12.5px] text-text-secondary hover:bg-surface-2 hover:text-foreground focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring disabled:cursor-default disabled:opacity-60 disabled:hover:bg-transparent disabled:hover:text-text-secondary";
const MENU_ITEM = "flex items-center gap-2 text-[12.5px]";

/**
 * Composer della chat: campo che cresce, + per allegare, microfono per dettare,
 * modalita', modello e ragionamento, Invia o Stop. Modello e ragionamento si scelgono nella bozza
 * o quando l'agente li può cambiare a sessione aperta. Invio invia,
 * Maiusc+Invio va a capo, Esc annulla la dettatura o ferma l'agente.
 */
export default function ChatComposer({
  tabId,
  agentName,
  features,
  controls,
  draft,
  ready,
  closed,
  awaitingTerminal,
  awaitingReply,
  awaitingCard,
  dialogOpen,
  working,
  focused,
  placeholder,
  mode,
  prelaunch = false,
  usage,
}: Props) {
  const { draft: value, setText, addFiles, pickFiles, pasteScreenshot, remove, clearSent, update } = draft;
  const sending = useStore(chatSendsStore, (s) => s[tabId] !== undefined);
  const inputRef = useRef<HTMLTextAreaElement>(null);
  useDictationCaret(tabId, inputRef, value.text);
  useDictationEscape(tabId, inputRef);
  const state = composerState({
    text: value.text,
    attachments: value.attachments,
    ready,
    closed,
    awaitingTerminal,
    awaitingReply,
    awaitingCard,
    dialogOpen,
    working,
    sending,
    canInterrupt: features?.interrupt === true,
  });

  useEffect(() => {
    if (!focused || state.readOnly) return;
    // Chi sta rispondendo nel riquadro del terminale tiene la tastiera.
    const host = document.activeElement?.closest<HTMLElement>("[data-terminal-host]:not([inert])");
    if (host?.dataset.terminalHost !== tabId) inputRef.current?.focus();
  }, [focused, state.readOnly, tabId]);

  useEffect(
    () =>
      paneHandles.register(tabId, {
        focusComposer: () => {
          const el = inputRef.current;
          if (el?.disabled) el.closest<HTMLElement>("[data-chat-root]")?.focus();
          else el?.focus();
        },
      }),
    [tabId],
  );

  // Il campo cresce con il testo fino a 220px, poi scorre.
  useEffect(() => {
    const el = inputRef.current;
    if (!el) return;
    el.style.height = "auto";
    el.style.height = `${Math.min(el.scrollHeight, 220)}px`;
  }, [value.text]);

  const send = async () => {
    const payload = sendPayload(value.text, value.attachments);
    if (!state.canSend || !payload) return;
    const sent = await sendChatMessage(tabId, payload.text, payload.ids);
    if (sent) clearSent(value.text, payload.ids);
  };

  const insert = (prefix: string, atStart: boolean) => {
    const text = atStart
      ? `${prefix}${value.text.replace(/^\/+/, "")}`
      : `${value.text}${value.text && !/\s$/.test(value.text) ? " " : ""}${prefix}`;
    setText(text);
    requestAnimationFrame(() => {
      const el = inputRef.current;
      if (!el) return;
      el.focus();
      const at = atStart ? prefix.length : text.length;
      el.setSelectionRange(at, at);
    });
  };

  const onKeyDown = (e: KeyboardEvent<HTMLTextAreaElement>) => {
    if (e.key === "Escape" && (working || dialogOpen) && features?.interrupt === true) {
      e.preventDefault();
      interruptChat(tabId);
      return;
    }
    if (e.key !== "Enter" || e.shiftKey || e.nativeEvent.isComposing) return;
    e.preventDefault();
    void send();
  };

  const onPaste = (e: ClipboardEvent<HTMLTextAreaElement>) => {
    const files = Array.from(e.clipboardData?.files ?? []);
    if (sending || files.length === 0) return;
    e.preventDefault();
    addFiles(files);
  };

  const activeMode = value.mode ?? mode;
  const modeInfo = activeMode ? modeOption(activeMode) : null;
  const controlBlocked = sending ? "Invio del messaggio in corso" : state.blockedReason;
  const modeCtl = controlState(
    prelaunch ? { live: false, reason: "Disponibile dopo l'avvio della sessione" } : controls?.mode,
    "Cosa può fare l'agente senza chiedere",
    controlBlocked,
  );
  const modelCtl = controlState(
    prelaunch && controls?.models.length ? { live: true, reason: null } : controls?.model,
    "Modello",
    controlBlocked,
  );

  // Solo i livelli del modello scelto; il predefinito del modello si vede anche se non e' stato scelto.
  const role = useChatRole(tabId);
  const modelId = value.model ?? (role?.model.kind === "id" ? role.model.value : null);
  const modelName =
    !modelId && role?.model.kind === "tier"
      ? role.model.value === "strong"
        ? "Forte"
        : "Standard"
      : modelLabel(controls?.models ?? [], modelId);
  const efforts = effortChoices(controls, modelId);
  const shownEffort =
    supportedEffort(efforts, value.effort ?? (!value.model ? role?.effort : null)) ?? efforts.defaultLevel;
  const effortCtl = controlState(
    prelaunch && efforts.levels.length ? { live: true, reason: null } : controls?.effort,
    "Ragionamento",
    controlBlocked,
  );
  const selectedEffortLabel = shownEffort ? effortLabel(shownEffort) : "Predefinito";

  const chooseModel = async (model: string) => {
    if (!prelaunch && !(await setChatModel(tabId, model))) return;
    // Il livello scelto resta solo se il nuovo modello lo supporta.
    const kept = supportedEffort(effortChoices(controls, model), value.effort ?? (!value.model ? role?.effort : null));
    update((d) => ({ ...d, model, effort: kept }));
  };
  const chooseEffort = async (effort: string) => {
    if (prelaunch || (await setChatEffort(tabId, effort))) update((d) => ({ ...d, effort }));
  };
  const chooseMode = async (next: PermissionMode) => {
    if (await setChatMode(tabId, next)) update((d) => ({ ...d, mode: next }));
  };

  return (
    <div className="flex flex-col gap-2 rounded-[20px] border border-border-strong bg-surface pb-2 pl-3 pr-2.5 pt-2.5 focus-within:border-[#3a4654]">
      {value.attachments.length > 0 && (
        <div className="flex flex-wrap gap-2" aria-label="Allegati del messaggio">
          {value.attachments.map((a) => (
            <ChatAttachmentView
              key={a.key}
              compact
              name={a.name}
              mime={a.mime}
              sizeText={a.size > 0 ? formatSize(a.size) : ""}
              previewUrl={a.previewUrl}
              uploading={a.status === "uploading"}
              error={a.error}
              onRemove={sending ? undefined : () => remove(a.key)}
            />
          ))}
        </div>
      )}
      <textarea
        ref={inputRef}
        rows={1}
        aria-label={`Messaggio per ${agentName}`}
        placeholder={state.blockedReason ?? placeholder}
        value={value.text}
        disabled={state.readOnly}
        // Durante l'invio il campo resta attivo (e col focus) ma non modificabile.
        readOnly={sending}
        onChange={(e) => setText(e.target.value)}
        onKeyDown={onKeyDown}
        onPaste={onPaste}
        className="max-h-[220px] min-h-[26px] w-full resize-none border-0 bg-transparent px-1 pt-1 text-[13.5px] leading-[1.55] text-foreground outline-none placeholder:text-faint disabled:opacity-60"
      />
      <DictationStatusLine tabId={tabId} />
      <div className="flex items-center gap-1">
        <DropdownMenu>
          <DropdownMenuTrigger asChild>
            <button
              type="button"
              className={ROUND}
              disabled={state.readOnly || sending}
              aria-label="Allega file, immagini o contesto"
              title="Allega"
            >
              <Plus className="h-4 w-4" aria-hidden="true" />
            </button>
          </DropdownMenuTrigger>
          <DropdownMenuContent side="top" align="start" className="w-64">
            <DropdownMenuItem className={MENU_ITEM} onSelect={() => void pickFiles()}>
              <FileUp className="h-3.5 w-3.5" aria-hidden="true" />
              Carica file o immagini
              <small className="ml-auto text-[11px] text-faint">o trascinali qui</small>
            </DropdownMenuItem>
            <DropdownMenuItem className={MENU_ITEM} onSelect={() => void pasteScreenshot()}>
              <ImagePlus className="h-3.5 w-3.5" aria-hidden="true" />
              Incolla screenshot
              <small className="ml-auto font-mono text-[11px] text-faint">Ctrl V</small>
            </DropdownMenuItem>
            <DropdownMenuItem className={MENU_ITEM} onSelect={() => insert("@", false)}>
              <AtSign className="h-3.5 w-3.5" aria-hidden="true" />
              File del workspace
              <small className="ml-auto font-mono text-[11px] text-faint">@</small>
            </DropdownMenuItem>
            <DropdownMenuItem className={MENU_ITEM} onSelect={() => insert("/", true)}>
              <Slash className="h-3.5 w-3.5" aria-hidden="true" />
              Comandi e skill
              <small className="ml-auto font-mono text-[11px] text-faint">/</small>
            </DropdownMenuItem>
          </DropdownMenuContent>
        </DropdownMenu>

        <DictationButton tabId={tabId} writable={!state.readOnly && !sending} className={ROUND} />

        <DropdownMenu>
          <DropdownMenuTrigger asChild>
            <button
              type="button"
              className={cn(PILL, modeInfo?.full && "text-status-attention disabled:hover:text-status-attention")}
              disabled={modeCtl.disabled}
              aria-label={modeInfo?.label ?? "Modalità"}
              title={[modeInfo?.label, modeCtl.title].filter(Boolean).join(" · ")}
            >
              <ShieldCheck className="h-3.5 w-3.5 flex-none" aria-hidden="true" />
              <span className="hidden truncate @[660px]:inline">{modeInfo?.label ?? "Modalità"}</span>
            </button>
          </DropdownMenuTrigger>
          <DropdownMenuContent side="top" align="start" className="w-72">
            <DropdownMenuLabel className="text-[11px] font-medium uppercase tracking-[0.07em] text-faint">
              Cosa può fare {agentName} senza chiedere
            </DropdownMenuLabel>
            {MODE_OPTIONS.map((o) => (
              <DropdownMenuItem
                key={o.mode}
                className="flex flex-col items-start gap-px"
                onSelect={() => void chooseMode(o.mode)}
              >
                <span className={cn("flex items-center gap-1.5", o.full && "text-status-attention")}>
                  {o.label}
                  {activeMode === o.mode && <Check className="h-3.5 w-3.5" aria-label="attuale" />}
                </span>
                <small className="text-[11px] text-faint">{o.description}</small>
              </DropdownMenuItem>
            ))}
          </DropdownMenuContent>
        </DropdownMenu>

        <span className="flex-1" />
        {!prelaunch && <ChatUsageIndicator tabId={tabId} usage={usage} />}
        {prelaunch && (
          <ChatRoleMenu tabId={tabId} disabled={sending} className={PILL} onChange={() => update(resetRoleOverrides)} />
        )}

        <DropdownMenu>
          <DropdownMenuTrigger asChild>
            <button
              type="button"
              className={PILL}
              disabled={modelCtl.disabled}
              aria-label={"Modello: " + modelName}
              title={modelName + " · " + modelCtl.title}
            >
              <Cpu className="size-4 shrink-0 @[410px]:hidden" />
              <span className="hidden truncate @[410px]:inline">{modelName}</span>
              <ChevronDown className="hidden @[540px]:block h-3.5 w-3.5 flex-none" aria-hidden="true" />
            </button>
          </DropdownMenuTrigger>
          <DropdownMenuContent side="top" align="end" className="max-h-[60vh] w-72 overflow-y-auto">
            <DropdownMenuLabel className="text-[11px] font-medium uppercase tracking-[0.07em] text-faint">
              {agentName}
            </DropdownMenuLabel>
            {(controls?.models ?? []).map((m) => (
              <DropdownMenuItem
                key={m.id}
                className={MENU_ITEM}
                disabled={modelCtl.disabled}
                title={modelCtl.disabled ? modelCtl.title : (m.description ?? undefined)}
                onSelect={() => void chooseModel(m.id)}
              >
                {m.label}
                {modelId === m.id && <Check className="ml-auto h-3.5 w-3.5" aria-label="attuale" />}
              </DropdownMenuItem>
            ))}
            {controls && controls.models.length === 0 && (
              <p className="px-2 pb-1 text-[11px] text-faint">Modello predefinito di {agentName}</p>
            )}
            {modelCtl.disabled && <p className="px-2 pb-1 text-[11px] text-faint">{modelCtl.title}</p>}
          </DropdownMenuContent>
        </DropdownMenu>

        {efforts.levels.length > 0 && (
          <DropdownMenu>
            <DropdownMenuTrigger asChild>
              <button
                type="button"
                className={cn(PILL, "shrink-0")}
                disabled={effortCtl.disabled}
                aria-label={`Ragionamento: ${selectedEffortLabel}`}
                title={selectedEffortLabel + " · " + effortCtl.title}
              >
                <Brain className="h-3.5 w-3.5 flex-none" aria-hidden="true" />
                <span className="hidden @[540px]:inline">{selectedEffortLabel}</span>
                <ChevronDown className="hidden @[540px]:block h-3.5 w-3.5 flex-none" aria-hidden="true" />
              </button>
            </DropdownMenuTrigger>
            <DropdownMenuContent side="top" align="end" className="max-h-[60vh] w-56 overflow-y-auto">
              <DropdownMenuLabel className="text-[11px] font-medium uppercase tracking-[0.07em] text-faint">
                Ragionamento
              </DropdownMenuLabel>
              <DropdownMenuRadioGroup
                aria-label="Livello di ragionamento"
                value={shownEffort ?? ""}
                onValueChange={(effort) => void chooseEffort(effort)}
              >
                {efforts.levels.map((level) => (
                  <DropdownMenuRadioItem
                    key={level.id}
                    value={level.id}
                    title={level.description ?? undefined}
                    className="gap-2 text-[12.5px]"
                  >
                    {effortLabel(level.id)}
                    {level.id === efforts.defaultLevel && (
                      <span className="ml-auto text-[11px] text-faint">Predefinito</span>
                    )}
                  </DropdownMenuRadioItem>
                ))}
              </DropdownMenuRadioGroup>
            </DropdownMenuContent>
          </DropdownMenu>
        )}

        {state.showStop ? (
          <button
            type="button"
            onClick={() => interruptChat(tabId)}
            aria-label="Ferma l'agente"
            title="Ferma (Esc)"
            className="grid h-8 w-8 flex-none place-items-center rounded-full bg-foreground text-background focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
          >
            <Square className="h-3.5 w-3.5 fill-current" aria-hidden="true" />
          </button>
        ) : (
          <button
            type="button"
            onClick={() => void send()}
            disabled={!state.canSend}
            aria-label="Invia"
            title={state.uploading ? "Attendi il caricamento degli allegati" : "Invia (Invio)"}
            className="grid h-8 w-8 flex-none place-items-center rounded-full bg-foreground text-background focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring disabled:bg-border-strong disabled:text-faint"
          >
            <ArrowUp className="h-4 w-4" aria-hidden="true" />
          </button>
        )}
      </div>
    </div>
  );
}
