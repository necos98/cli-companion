import { roleSuggestions } from "../../lib/chatRoles";
import { useChatRole } from "./ChatRoleMenu";
import { useCallback, useEffect, useMemo, useRef, useState, useSyncExternalStore } from "react";
import type { DragEvent } from "react";
import { ImagePlus } from "lucide-react";
import { loadChatControls } from "../../app/actions/chat";
import { switchPaneView } from "../../app/actions/panes";
import { showTerminalPeek } from "../../app/actions/terminalPeek";
import { chatProposalFocus } from "../../app/actions/chatProposals";
import { chatKeeper } from "../../app/chatKeeper";
import { loadProject } from "../../app/project";
import { chatBlocks } from "../../lib/chatBlocks";
import { chatProposalKey, chatTimeline, sessionProposals } from "../../lib/chatProposals";
import { askingKey } from "../../lib/chatQuestions";
import { dialogState } from "../../lib/chatDialog";
import { turnTotals } from "../../lib/chatUsage";
import { composerPlaceholder, sessionMode } from "../../lib/chatComposer";
import type { ChatControls } from "../../lib/tauri";
import type { PermissionMode } from "../../bindings/PermissionMode";
import { useStore } from "../../hooks/useStore";
import { cn } from "../../lib/utils";
import { queueStore } from "../../stores/queue";
import { projectsStore } from "../../stores/project";
import { runtimeStore } from "../../stores/tabRuntime";
import { isAnswering, peekOf, terminalPeekStore } from "../../stores/terminalPeek";
import { workspacesStore } from "../../stores/workspaces";
import { Button } from "../ui/button";
import ChatComposer from "./ChatComposer";
import ChatMessageList from "./ChatMessageList";
import ChatNotices from "./ChatNotices";
import ChatProposalCard, { ChatProposalDetail } from "./ChatProposalCard";
import ChatWorking from "./ChatWorking";
import ProposedQuestions from "./ProposedQuestions";
import QueueOverlay from "./QueueOverlay";
import WorkerQuestionCard from "./WorkerQuestionCard";
import { useChatQuestions } from "./useChatQuestions";
import { useQueueOverlay } from "./useQueueOverlay";
import { useComposerDraft } from "./useComposerDraft";
import { useDictationVisibility } from "./useDictation";
import { useTerminalPeek } from "./useTerminalPeek";

/** Cosa sa la chat della sua sessione, oltre alla conversazione (da `TerminalPane`). */
export interface ChatPaneInfo {
  agentName: string;
  workspaceName: string;
  /** Workspace della sessione: l'overlay mostra la sua coda. */
  workspaceId: string | null;
  /** L'agente sta lavorando. */
  working: boolean;
  /** Titolo del task, per la chat di un worker; null per una sessione normale. */
  workerTitle: string | null;
  /** Modalita' dei worker del workspace (vale solo per un worker). */
  workerPermission: PermissionMode | null;
  /** Apre la vista delle modifiche della sessione. */
  onShowChanges?: () => void;
  /** Apre un file modificato (il percorso della scheda "file modificati") nel pannello della sessione. */
  onOpenFile?: (path: string) => void;
}

interface Props {
  tabId: string;
  agentId: string;
  prelaunch?: boolean;
  starting?: boolean;
  /** Il pannello riceve la tastiera. */
  focused: boolean;
  /** Il pannello e' visibile. */
  active: boolean;
  /** L'agente aspetta una risposta (permesso o domanda). */
  awaitingAnswer: boolean;
  info?: ChatPaneInfo;
}

/** Tentativi automatici di apertura (il terminale del tab puo' non essere ancora partito). */
const AUTO_RETRIES = 5;
const AUTO_RETRY_MS = 1500;

/** L'istante in cui l'agente ha cominciato a lavorare (o null se e' fermo). */
function useWorkingSince(working: boolean): number | null {
  const [since, setSince] = useState<number | null>(() => (working ? Date.now() : null));
  useEffect(() => {
    setSince((prev) => (working ? (prev ?? Date.now()) : null));
  }, [working]);
  return since;
}

/** I file trascinati contengono file veri (non un pannello o del testo). */
const hasFiles = (e: DragEvent) => Array.from(e.dataTransfer?.types ?? []).includes("Files");

/**
 * Chat di un tab, come nel prototipo: colonna centrale con i messaggi, composer
 * in fondo (al centro se la conversazione e' vuota), trascina e rilascia sull'intera
 * chat. Legge la sessione dal `chatKeeper`, che sopravvive ai cambi di vista.
 */
export default function ChatView({
  tabId,
  agentId,
  prelaunch,
  starting,
  focused,
  active,
  awaitingAnswer,
  info,
}: Props) {
  const subscribe = useCallback(
    (listener: () => void) =>
      prelaunch ? chatKeeper.observe(tabId, listener) : chatKeeper.subscribe(tabId, agentId, listener),
    [tabId, agentId, prelaunch],
  );
  const getSnapshot = useCallback(() => chatKeeper.get(tabId), [tabId]);
  const session = useSyncExternalStore(subscribe, getSnapshot);
  const { status, error, features, chat } = session;
  const draft = useComposerDraft(tabId);
  const role = useChatRole(tabId);
  const [controls, setControls] = useState<ChatControls | null>(null);
  const [dragging, setDragging] = useState(false);
  const dragDepth = useRef(0);
  const retries = useRef(0);

  const queue = useQueueOverlay(info?.workspaceId);
  const workspaceId = info?.workspaceId;
  const workspace = useStore(workspacesStore, (s) => s.list.find((w) => w.id === workspaceId));
  const project = useStore(projectsStore, (s) => (workspaceId ? s.views[workspaceId] : undefined));
  const focusRequest = useStore(chatProposalFocus, (request) => (request?.tabId === tabId ? request : null));
  const [detailId, setDetailId] = useState<string | null>(null);
  const detailTrigger = useRef<HTMLElement | null>(null);
  const [jump, setJump] = useState<{ key: string }>();
  const proposals = useMemo(
    () => sessionProposals(tabId, queue.board ?? undefined, project, workspace?.project_enabled === true),
    [tabId, queue.board, project, workspace?.project_enabled],
  );
  const pendingProposals = proposals.filter((proposal) => proposal.pending);
  const detail = proposals.find((proposal) => proposal.id === detailId);

  useEffect(() => {
    if (active && workspaceId && workspace?.project_enabled === false && !project) loadProject(workspaceId);
  }, [active, project, workspace?.project_enabled, workspaceId]);

  useEffect(() => {
    if (!active || !focusRequest) return;
    setJump({ key: chatProposalKey(focusRequest.proposalId) });
    chatProposalFocus.update((request) => (request === focusRequest ? null : request));
  }, [active, focusRequest]);
  const overlayOpen = useStore(queueStore, (s) => s.overlayOpen);
  const agentName = info?.agentName ?? "l'agente";
  const working = info?.working === true;
  const since = useWorkingSince(working);

  useEffect(() => {
    let live = true;
    setControls(null);
    loadChatControls(agentId, tabId, info?.workspaceId).then(
      (c) => live && setControls(c),
      () => live && setControls(null),
    );
    return () => {
      live = false;
    };
  }, [agentId, tabId, info?.workspaceId]);

  // Il terminale del tab puo' partire dopo la chat: si riprova da soli qualche volta.
  useEffect(() => {
    if (status === "ready") retries.current = 0;
    if (status !== "error" || retries.current >= AUTO_RETRIES) return;
    const id = setTimeout(() => {
      retries.current += 1;
      chatKeeper.retry(tabId);
    }, AUTO_RETRY_MS);
    return () => clearTimeout(id);
  }, [status, tabId]);

  const blocks = useMemo(
    () => chatTimeline(chatBlocks(chat.order, chat.byId), proposals),
    [chat.order, chat.byId, proposals],
  );
  const openTerminal = useCallback(() => switchPaneView(tabId, "terminal"), [tabId]);
  const peekTerminal = useCallback(() => showTerminalPeek(tabId), [tabId]);

  const startup = useStore(runtimeStore, (s) => s[tabId]?.startup);
  // Cio' a cui si risponde da una scheda non va cercato nel terminale, e cosi' un dialogo di avvio riconosciuto.
  const questions = useChatQuestions(tabId, workspaceId, chat, features);
  const typesInTerminal = features?.types_in_terminal === true;
  const answering = useStore(terminalPeekStore, (s) => isAnswering(peekOf(s, tabId)));
  const dialog = dialogState({
    typesInTerminal,
    dialogOpen: chat.dialogOpen,
    agentWaits: awaitingAnswer,
    working,
    questionInTerminal: questions.inTerminal,
    answerHere: questions.answerHere,
    answering,
  });
  const stuck = startup?.kind === "waiting" && startup.dialog === null;
  const peek = useTerminalPeek(tabId, !prelaunch && (dialog.inTerminal || stuck), typesInTerminal, chat.byId);
  const onShowChanges = info?.onShowChanges;
  const onOpenFile = info?.onOpenFile;

  const onDragEnter = (e: DragEvent) => {
    if (!hasFiles(e)) return;
    e.preventDefault();
    dragDepth.current += 1;
    setDragging(true);
  };
  const onDragOver = (e: DragEvent) => {
    if (!hasFiles(e)) return;
    e.preventDefault();
    e.stopPropagation();
    e.dataTransfer.dropEffect = "copy";
  };
  const onDragLeave = (e: DragEvent) => {
    if (!hasFiles(e)) return;
    dragDepth.current = Math.max(0, dragDepth.current - 1);
    if (dragDepth.current === 0) setDragging(false);
  };
  const onDrop = (e: DragEvent) => {
    if (!hasFiles(e)) return;
    e.preventDefault();
    e.stopPropagation();
    dragDepth.current = 0;
    setDragging(false);
    if ((prelaunch || status === "ready") && !starting && !chat.closed)
      draft.addFiles(Array.from(e.dataTransfer.files));
  };

  const chatUnavailable = status === "error" && retries.current >= AUTO_RETRIES;
  const retryChat = () => {
    retries.current = 0;
    chatKeeper.retry(tabId);
  };
  const composerShown = !chatUnavailable || proposals.length > 0;
  useDictationVisibility(tabId, active && composerShown);
  if (!composerShown) {
    return (
      <div role="alert" className="flex h-full flex-col items-center justify-center gap-3 px-6 text-center text-sm">
        <p className="text-destructive">{error}</p>
        <div className="flex gap-2">
          <Button variant="outline" size="sm" onClick={retryChat}>
            Riprova
          </Button>
          <Button variant="ghost" size="sm" onClick={openTerminal}>
            Apri il terminale
          </Button>
        </div>
      </div>
    );
  }

  const mode = sessionMode(info?.workerTitle != null, info?.workerPermission, controls?.interactive_mode);
  const composer = (
    <ChatComposer
      tabId={tabId}
      agentName={agentName}
      features={features}
      controls={controls}
      draft={draft}
      usage={chat.usage ?? turnTotals(chat.byId)}
      prelaunch={prelaunch}
      ready={prelaunch || status === "ready"}
      closed={chat.closed || startup?.kind === "ended"}
      awaitingTerminal={dialog.awaitingTerminal}
      awaitingReply={questions.awaitingReply}
      awaitingCard={dialog.awaitingCard}
      dialogOpen={chat.dialogOpen}
      working={working}
      focused={focused && active}
      placeholder={composerPlaceholder(agentName, info?.workerTitle ?? null)}
      mode={mode}
    />
  );
  const notices = (
    <>
      <ChatNotices
        tabId={tabId}
        agentName={info?.agentName ?? "L'agente"}
        startup={startup}
        closed={chat.closed}
        closedReason={chat.closedReason}
        awaitingTerminal={dialog.awaitingTerminal}
        maybeAnswered={dialog.maybeAnswered}
        peekOpen={peek.open}
        announcement={questions.announcement}
      />
      {questions.asking && workspaceId && (
        <WorkerQuestionCard
          key={askingKey(questions.asking)}
          tabId={tabId}
          workspaceId={workspaceId}
          {...questions.asking}
        />
      )}
      {questions.proposed.length > 0 && workspaceId && (
        <ProposedQuestions tabId={tabId} workspaceId={workspaceId} questions={questions.proposed} />
      )}
    </>
  );
  const empty = blocks.length === 0;
  const jumpToProposal = () => {
    const index = pendingProposals.findIndex((entry) => chatProposalKey(entry.id) === jump?.key);
    const next = pendingProposals[(index + 1) % pendingProposals.length];
    if (next) setJump({ key: chatProposalKey(next.id) });
  };
  const proposalCount = pendingProposals.length;
  const proposalLabel = `${proposalCount} ${proposalCount === 1 ? "proposta" : "proposte"} da decidere`;

  return (
    <div
      data-chat-root
      tabIndex={-1}
      // Contenitore anche in altezza: le domande dei worker si misurano sul pannello, non sulla finestra.
      className="relative h-full min-h-0 bg-base outline-none [container-type:size]"
      onKeyDown={(e) => {
        if (e.key !== "F6" || prelaunch || starting) return;
        e.preventDefault();
        peekTerminal();
      }}
    >
      {queue.board && queue.model && info?.workspaceId && (
        <QueueOverlay workspaceId={info.workspaceId} tabId={tabId} board={queue.board} model={queue.model} />
      )}
      <div
        className={cn(
          "relative flex h-full min-h-0 flex-col bg-base",
          // Con l'overlay aperto la conversazione lascia posto alla coda, se la chat è abbastanza larga.
          queue.model && overlayOpen && "@[900px]:pl-[300px]",
        )}
        onDragEnter={onDragEnter}
        onDragOver={onDragOver}
        onDragLeave={onDragLeave}
        onDrop={onDrop}
      >
        {dragging && (
          <div className="pointer-events-none absolute inset-2.5 z-10 grid place-items-center rounded-[18px] border-2 border-dashed border-faint bg-base/90 text-center text-text-secondary">
            <div>
              <ImagePlus className="mx-auto h-5 w-5" aria-hidden="true" />
              <b className="mt-2 block text-[15px] font-medium text-foreground">Rilascia per allegare</b>
              Immagini, PDF, log, qualsiasi file
            </div>
          </div>
        )}
        {empty ? (
          <div className="flex min-h-0 flex-1 flex-col justify-center-safe overflow-y-auto px-2 @[520px]:px-6 pb-[8vh] pt-6">
            <h2 className="mb-[22px] text-balance text-center text-lg @[540px]:text-2xl font-medium tracking-[-0.02em]">
              {starting || (!prelaunch && status === "loading")
                ? "Apertura della chat…"
                : `Cosa facciamo in ${info?.workspaceName ?? "questo progetto"}?`}
            </h2>
            <div className="mx-auto w-full max-w-[760px]">
              {notices}
              {composer}
            </div>
            <div className="mt-3.5 flex flex-wrap justify-center gap-2">
              {roleSuggestions(role).map(([label, text]) => (
                <Button key={label} variant="ghost" size="sm" onClick={() => draft.setText(text)}>
                  {label}
                </Button>
              ))}
            </div>
          </div>
        ) : (
          <>
            <ChatMessageList
              tabId={tabId}
              blocks={blocks}
              features={features}
              footer={since !== null ? <ChatWorking since={since} /> : undefined}
              onShowChanges={onShowChanges}
              onOpenFile={onOpenFile}
              onOpenTerminal={peekTerminal}
              reveal={active ? jump : undefined}
              renderProposal={(proposal) => (
                <ChatProposalCard
                  proposal={proposal}
                  board={queue.board}
                  openDetail={(event) => {
                    detailTrigger.current = event.currentTarget;
                    setDetailId(proposal.id);
                  }}
                />
              )}
            />
            {chatUnavailable && (
              <div className="mx-auto w-full max-w-[760px] px-2 @[520px]:px-6 pb-2">
                <div role="alert" className="flex flex-wrap items-center gap-2 text-xs">
                  <p className="min-w-0 flex-1 break-words text-destructive">{error}</p>
                  <Button variant="ghost" size="sm" onClick={retryChat}>
                    Riprova
                  </Button>
                  <Button variant="outline" size="sm" onClick={openTerminal}>
                    Apri il terminale
                  </Button>
                </div>
              </div>
            )}
            <div className="flex-none px-2 @[520px]:px-6 pb-4">
              <div className="mx-auto max-w-[760px]">
                {notices}
                {proposalCount > 0 && (
                  <Button
                    type="button"
                    size="sm"
                    variant="ghost"
                    className="mb-1 h-6 px-2 text-primary"
                    onClick={jumpToProposal}
                  >
                    {proposalLabel}
                  </Button>
                )}
                {composer}
              </div>
            </div>
          </>
        )}
      </div>
      {workspace && (
        <ChatProposalDetail
          proposal={active ? detail : undefined}
          workspace={workspace}
          board={queue.board}
          onClose={() => setDetailId(null)}
          onClosed={() => {
            if (detailTrigger.current?.getClientRects().length) detailTrigger.current.focus();
            detailTrigger.current = null;
          }}
        />
      )}
    </div>
  );
}
