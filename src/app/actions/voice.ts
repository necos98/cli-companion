// La conversazione a voce collegata all'app: microfono condiviso, motore e voce nel backend, casse del browser,
// assistente. Le regole sono in `lib/voice`. Né l'audio né il testo finiscono nei log.

import { Channel } from "@tauri-apps/api/core";
import type { VoiceEvent } from "../../bindings/VoiceEvent";
import type { VoiceShortcut } from "../../bindings/VoiceShortcut";
import type { VoiceStatus } from "../../bindings/VoiceStatus";
import { errorMessage, report } from "../../lib/errors";
import { noticeStore } from "../../lib/notices";
import { api } from "../../lib/tauri";
import { waitingProposals } from "../../lib/voice/announcements";
import { createConversation } from "../../lib/voice/conversation";
import type { Conversation } from "../../lib/voice/conversation";
import { voiceInstalled, voiceProblem } from "../../lib/voiceStatus";
import { assistantStore } from "../../stores/assistant";
import { boardsStore } from "../../stores/boards";
import { voiceStore } from "../../stores/voice";
import { visibleWorkspaces, workspacesStore } from "../../stores/workspaces";
import { microphone } from "../microphone";
import { createPlayer } from "../voice/player";
import { askAssistant, openAssistant } from "./assistant";

const NOTICE_KEY = "voice";
const ASSISTANT_OFF = "Per parlare con l'assistente attivalo prima nel suo pannello.";

let conversation: Conversation | null = null;
/** Un avvio alla volta: prima di ascoltare si leggono stato e conversazione. */
let starting = false;
/** Il tasto è premuto: tenendo premuto per parlare vale anche mentre ci si prepara. */
let held = false;

const isOpen = (): boolean => voiceStore.getState().phase !== "off";
const holds = (): boolean => voiceStore.getState().status?.settings.mode === "hold";

export async function loadVoiceStatus(): Promise<VoiceStatus> {
  const status = await api.voiceStatus();
  voiceStore.statusLoaded(status);
  return status;
}

/** Rilegge cosa è installato senza farne dipendere altro: un errore resta nel log. */
export function refreshVoiceStatus(): void {
  loadVoiceStatus().catch((e) => report("lettura dello stato della voce", e));
}

const warn = (text: string): void => noticeStore.push({ key: NOTICE_KEY, level: "warning", text });

function converse(status: VoiceStatus): void {
  const player = createPlayer();
  const proposalsChanged = (): void => conversation?.proposalsChanged();
  const subscriptions = [
    assistantStore.subscribe(() => {
      const { view } = assistantStore.getState();
      if (view) conversation?.assistantChanged(view);
    }),
    boardsStore.subscribe(proposalsChanged),
    workspacesStore.subscribe(proposalsChanged),
  ];
  const current = createConversation({
    settings: status.settings,
    view: () => assistantStore.getState().view,
    ask: (text) => api.assistantAsk(text, "spoken"),
    keep: (text) => {
      if (assistantStore.getState().draft === "") assistantStore.setDraft(text);
    },
    interrupt: () => void api.assistantInterrupt().catch((e) => report("interruzione a voce", e)),
    decide: (decision, id) => (decision === "confirm" ? api.assistantConfirm(id) : api.assistantCancel(id)),
    proposals: () => waitingProposals(boardsStore.getState().boards, visibleWorkspaces(workspacesStore.getState())),
    // Backend e interfaccia stanno sullo stesso PC: è lo stesso orologio.
    startedAt: Date.now(),
    announce: async ({ workspaceId, id }) => {
      assistantStore.viewLoaded(await api.assistantAnnounceProposal(workspaceId, id));
    },
    listen: microphone.listen,
    sendAudio: api.voiceAudio,
    sendSignal: api.voiceSignal,
    level: voiceStore.levelChanged,
    startEngine: (onEvent) => {
      const channel = new Channel<VoiceEvent>();
      channel.onmessage = onEvent;
      return api.voiceStart(channel);
    },
    stopEngine: () => {
      // Una chiusura tardiva non spegne la conversazione che è cominciata dopo: quella ha già chiuso la precedente.
      if (conversation !== null && conversation !== current) return;
      api.voiceStop().catch((e) => report("chiusura dell'ascolto", e));
    },
    speech: {
      synthesize: async (text) => player.clip(await api.voiceSpeak(text)),
      pause: player.pause,
      resume: player.resume,
      silence: player.silence,
    },
    closeSpeech: player.close,
    turnTone: player.tone,
    later: (ms, run) => {
      const timer = setTimeout(run, ms);
      return () => clearTimeout(timer);
    },
    now: () => performance.now(),
    show: (patch) => {
      voiceStore.show(patch);
      // A conversazione chiusa il pannello può non esserci: il motivo si vede comunque.
      if (patch.phase === "off" && patch.notice) warn(patch.notice);
    },
    measured: (ms) => console.info(`[voce] primo suono dopo ${Math.round(ms + player.latencyMs())} ms`),
    onError: report,
    onClosed: () => {
      for (const unsubscribe of subscriptions) unsubscribe();
      conversation = null;
      refreshVoiceStatus();
    },
  });
  conversation = current;
  current.begin();
  if (held) current.press();
}

/** Avvia la conversazione, o dice cosa manca. */
export async function startVoice(): Promise<void> {
  if (starting || isOpen()) return;
  starting = true;
  try {
    const [status, view] = await Promise.all([loadVoiceStatus(), api.assistantView()]);
    assistantStore.viewLoaded(view);
    if (!view.enabled || view.agent === null) {
      openAssistant();
      warn(ASSISTANT_OFF);
      return;
    }
    // Prima ciò che l'installazione non risolve.
    const problem = voiceProblem(status);
    if (problem) warn(problem);
    else if (!voiceInstalled(status)) voiceStore.setInstallOpen(true);
    else {
      api.assistantWarm().catch((e) => report("preparazione dell'assistente", e));
      converse(status);
    }
  } catch (e) {
    report("avvio della conversazione a voce", e);
    warn(errorMessage(e));
  } finally {
    starting = false;
  }
}

/** Spegne il microfono e zittisce la voce; la risposta scritta continua nel pannello. */
export function stopVoice(): void {
  conversation?.close(null);
}

export function toggleVoice(): void {
  if (isOpen()) stopVoice();
  else void startVoice();
}

/** Dalla palette: la conversazione si segue nel pannello. */
export function startVoiceInPanel(): void {
  openAssistant();
  void startVoice();
}

/** Zittisce la voce e ferma la risposta, restando in conversazione. */
export function interruptVoice(): void {
  conversation?.interrupt();
}

/** Il tasto è stato premuto: tenendo premuto per parlare ascolta, altrimenti avvia o chiude. */
export function pressVoice(): void {
  if (held) return;
  held = true;
  if (!holds()) toggleVoice();
  else if (conversation) conversation.press();
  else void startVoice();
}

export function releaseVoice(): void {
  if (!held) return;
  held = false;
  conversation?.release();
}

export function onVoiceShortcut({ pressed }: VoiceShortcut): void {
  if (pressed) pressVoice();
  else releaseVoice();
}

/** L'ultima frase è stata capita male: passa nel campo, pronta da correggere. */
export function correctHeard(): void {
  const { heard } = voiceStore.getState();
  if (heard === null || !conversation) return;
  conversation.correct();
  assistantStore.setDraft(heard);
}

/** Manda ciò che è scritto nel campo: al posto della frase capita male, se la si sta correggendo. */
export async function sendDraft(text: string): Promise<void> {
  const correcting = voiceStore.getState().phase === "correcting";
  const sent = await askAssistant(text, correcting ? "corrected" : "typed");
  if (correcting && sent) conversation?.corrected();
}

/** Torna in ascolto senza correggere. */
export function resumeListening(): void {
  conversation?.corrected();
}
