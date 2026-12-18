import { memo, useEffect, useMemo, useRef } from "react";
import type { ReactNode } from "react";
import { Terminal } from "@xterm/xterm";
import type { IMarker } from "@xterm/xterm";
import { FitAddon } from "@xterm/addon-fit";
import { SerializeAddon } from "@xterm/addon-serialize";
import "@xterm/xterm/css/xterm.css";
import { readText, writeText } from "@tauri-apps/plugin-clipboard-manager";
import { Channel } from "@tauri-apps/api/core";
import { api } from "../lib/tauri";
import { fitBatch } from "../app/fitBatch";
import { ptyKeeper } from "../app/ptyKeeper";
import { sessionDot } from "../lib/chatSession";
import type { FitTarget } from "../lib/fitBatch";
import type { SessionLease } from "../lib/ptyKeeper";
import { ignoreError, report } from "../lib/errors";
import { isTerminalReply } from "../lib/agents";
import type { TabStatus } from "../lib/agents";
import type { Rect } from "../lib/layout";
import { RESTORE_SEPARATOR, SCROLLBACK_LINES, SCROLLBACK_SAVE_MS } from "../lib/session";
import { cn } from "../lib/utils";
import PaneHeader from "./PaneHeader";
import type { PaneProject } from "./PaneHeader";
import ChatView from "./chat/ChatView";
import { settleChatLaunch } from "../app/actions/chatLaunch";
import type { ChatPaneInfo } from "./chat/ChatView";
import { useInertRef } from "./workbench/useInertRef";
import { useStore } from "../hooks/useStore";
import type { PaneView } from "../stores/paneView";
import { peekOf, terminalPeekStore } from "../stores/terminalPeek";
import TerminalPeekBar from "./TerminalPeekBar";
import { useReturnFocus } from "./useReturnFocus";
import type { PtyEvent } from "../lib/tauri";
import type { BranchLabel } from "../lib/gitInfo";
import { clipboardKeyAction, createBusyTracker, resolvePasteAction, sanitizeTerminalTitle } from "../lib/terminal";
import { paneHandles, screenLines } from "../lib/terminalScreen";
import { TERMINAL_THEME } from "../lib/terminalTheme";
import {
  LAUNCH_AFTER_OUTPUT_MS,
  LAUNCH_FALLBACK_MS,
  buildLaunchInput,
  resolveLaunchCommand,
  shouldInjectLaunch,
} from "../lib/launch";

interface Props {
  /** Chiave del tab: diventa `CLI_COMPANION_SESSION` per gli hook degli agenti. */
  tabId: string;
  /** Workspace del tab (cartella e ambiente del pty). */
  workspaceId: string;
  /** Comando dell'avvio da eseguire all'apertura ("" = shell semplice). */
  initialCommand: string;
  pendingLaunch?: boolean;
  starting?: boolean;
  /** Tab ripristinato da una sessione precedente: mostra prima la cronologia salvata. */
  restore?: boolean;
  /** Posizione e dimensione nell'area del gruppo, in percentuale. */
  rect: Rect | null;
  /** Visibile: gruppo attivo e non nascosto da un pannello massimizzato. */
  active: boolean;
  /** Riceve la tastiera (pannello attivo del gruppo attivo). */
  focused: boolean;
  label: string;
  /** Nome del ruolo (Bot) da cui è nata la sessione. */
  labelPrefix?: string;
  /** Il pannello è nella dashboard dei terminali: il suo progetto, in testa all'intestazione. */
  project?: PaneProject;
  status: TabStatus;
  maximized: boolean;
  /** Evidenzia il pannello come bersaglio di un trascinamento. */
  dropTarget: boolean;
  // Callback stabili (funzioni di modulo, le stesse per tutti i tab): ricevono il
  // `tabId`, cosi' il componente memoizzato si ridisegna solo se cambia una prop visibile.
  onActivate: (tabId: string) => void;
  onClose: (tabId: string) => void;
  onToggleMaximize: (tabId: string) => void;
  onPaneDragStart: (tabId: string) => void;
  onPaneDragOver: (tabId: string) => void;
  onPaneDragLeave: (tabId: string) => void;
  onPaneDrop: (tabId: string) => void;
  onPaneDragEnd: () => void;
  /** Registra (o rimuove, con null) il salvataggio dello scrollback di questo tab. */
  registerFlush?: (tabId: string, flush: (() => Promise<void>) | null) => void;
  onExit: (tabId: string) => void;
  onTitle?: (tabId: string, title: string) => void;
  onStatus?: (tabId: string, busy: boolean) => void;
  /** Il comando di avvio e' arrivato nel terminale. */
  onLaunched?: (tabId: string) => void;
  /** Input dell'utente nel terminale (`enter` = contiene Invio). */
  onInput?: (tabId: string, enter: boolean) => void;
  /**
   * Sequenza da inviare al pty al posto di Ctrl+V quando gli appunti non
   * hanno testo (profilo di input dell'agente del tab, già risolto per
   * l'ambiente del workspace); null = Ctrl+V grezzo.
   */
  imagePasteSeq?: string | null;
  /** Cartella di lavoro al posto di quella del workspace (sessioni automatiche). */
  cwd?: string | null;
  /**
   * Tab automatico: stato del worker e tooltip dell'intestazione. Presente =
   * lo scrollback non viene salvato (il tab non e' mai ripristinato).
   */
  automation?: { status: string; tooltip: string };
  /** Tab di un Bot con la skill Task Intake (badge INTAKE). */
  intake?: boolean;
  /** Utilizzo di token della sessione dell'agente (intestazione). */
  usage?: { text: string; title: string };
  /** Branch del terminale (intestazione). */
  branch?: BranchLabel | null;
  /** Agente del tab se ha la vista Chat (mostra il selettore Terminale | Chat); null = solo terminale. */
  chatAgentId?: string | null;
  /** L'agente aspetta una risposta nel terminale: il composer della chat e' in sola lettura. */
  awaitingAnswer?: boolean;
  /** Vista mostrata (gia' ridotta a "terminal" se la chat non e' disponibile). */
  paneView?: PaneView;
  onPaneViewChange?: (tabId: string, view: PaneView) => void;
  // fase 4a: chat
  /** Agente, inizio e modifiche della sessione, per l'intestazione. */
  sessionMeta?: {
    agentName: string | null;
    startedAt: number;
    changes: number;
    panelOpen: boolean;
    onTogglePanel?: () => void;
  };
  /** Cio' che la chat sa della sessione (agente, workspace, worker, modifiche). */
  chatInfo?: ChatPaneInfo;
  /** Pannello destro della sessione (Modifiche e File), accanto alla chat o al terminale; assente = chiuso. */
  sidePanel?: ReactNode;
  /** Larghezza del pannello destro, in percentuale del pannello. */
  sidePanelWidth?: number;
}

function TerminalView({
  tabId,
  workspaceId,
  initialCommand,
  pendingLaunch,
  starting,
  restore = false,
  rect,
  active,
  focused,
  label,
  labelPrefix,
  project,
  status: paneStatus,
  maximized,
  dropTarget,
  onActivate,
  onClose,
  onToggleMaximize,
  onPaneDragStart,
  onPaneDragOver,
  onPaneDragLeave,
  onPaneDrop,
  onPaneDragEnd,
  registerFlush,
  onExit,
  onTitle,
  onStatus,
  onLaunched,
  onInput,
  imagePasteSeq = null,
  cwd = null,
  automation,
  usage,
  intake,
  branch,
  chatAgentId = null,
  awaitingAnswer = false,
  paneView = "terminal",
  onPaneViewChange,
  sessionMeta,
  chatInfo,
  sidePanel,
  sidePanelWidth = 40,
}: Props) {
  const containerRef = useRef<HTMLDivElement>(null);
  const onExitRef = useRef(onExit);
  onExitRef.current = onExit;
  const onTitleRef = useRef(onTitle);
  onTitleRef.current = onTitle;
  const onStatusRef = useRef(onStatus);
  onStatusRef.current = onStatus;
  const onLaunchedRef = useRef(onLaunched);
  onLaunchedRef.current = onLaunched;
  const onInputRef = useRef(onInput);
  onInputRef.current = onInput;
  const imagePasteSeqRef = useRef(imagePasteSeq);
  imagePasteSeqRef.current = imagePasteSeq;
  const registerFlushRef = useRef(registerFlush);
  registerFlushRef.current = registerFlush;
  const chatShown = chatAgentId !== null && (pendingLaunch || paneView === "chat");
  const peekOpen = useStore(terminalPeekStore, (s) => peekOf(s, tabId).open);
  const peekShown = chatShown && !pendingLaunch && peekOpen;
  const peekShownRef = useRef(peekShown);
  peekShownRef.current = peekShown;
  const restoreRef = useRef(restore);
  const activeRef = useRef(active);
  activeRef.current = active;
  const sessionRef = useRef(0);
  const termRef = useRef<Terminal | null>(null);
  // Ultima dimensione inviata al pty (per sessione): evita ptyResize ridondanti.
  const lastSizeRef = useRef({ session: 0, cols: 0, rows: 0 });
  const fitTargetRef = useRef<FitTarget | null>(null);
  // Catturato al mount: modifiche successive agli avvii valgono
  // solo per i terminali aperti dopo.
  const pendingCommandRef = useRef(initialCommand);
  pendingCommandRef.current = initialCommand;
  const terminalEnabled = !pendingLaunch || starting === true;
  const inDashboard = project !== undefined;
  // Nella dashboard chi aspetta l'utente risalta anche dal bordo.
  const waiting = inDashboard && sessionDot(paneStatus.tone, automation?.status) === "wait";
  const cwdRef = useRef(cwd);
  // I tab automatici non si ripristinano: niente salvataggio dello scrollback.
  const skipScrollbackRef = useRef(automation !== undefined);

  useEffect(() => {
    if (!terminalEnabled) return;
    const el = containerRef.current;
    if (!el) return;

    const term = new Terminal({
      fontSize: 13,
      fontFamily: '"Geist Mono Variable", "Geist Mono", Consolas, "Cascadia Code", monospace',
      theme: TERMINAL_THEME,
      scrollback: 5000,
    });
    const fit = new FitAddon();
    term.loadAddon(fit);
    const serialize = new SerializeAddon();
    term.loadAddon(serialize);
    term.open(el);
    fit.fit();
    termRef.current = term;

    let disposed = false;
    // Adattamento al riquadro, insieme a quello degli altri terminali (`fitBatch`). ptyResize solo se
    // righe/colonne sono cambiate rispetto all'ultimo invio per la sessione corrente (nuova sessione =
    // dimensione azzerata).
    const fitTarget: FitTarget = {
      measure: () => {
        if (disposed || !activeRef.current || sessionRef.current === 0) return null;
        const size = fit.proposeDimensions();
        return size && Number.isFinite(size.cols) && Number.isFinite(size.rows) ? size : null;
      },
      apply: ({ cols, rows }) => {
        if (term.cols !== cols || term.rows !== rows) term.resize(cols, rows);
        const s = sessionRef.current;
        const last = lastSizeRef.current;
        if (last.session === s && last.cols === cols && last.rows === rows) return;
        lastSizeRef.current = { session: s, cols, rows };
        void api.ptyResize(s, cols, rows).catch((e) => report("ridimensionamento del terminale", e));
      },
    };
    fitTargetRef.current = fitTarget;
    // Aggancio alla sessione del tab: sopravvive a un rimontaggio rapido.
    let lease: SessionLease | null = null;

    // Il font è bundlato ma caricato in modo lazy: xterm misura la cella al
    // primo render, quindi a font arrivato rilanciamo la misura (riassegnando
    // fontFamily) e rifacciamo il fit.
    void document.fonts
      .load('13px "Geist Mono Variable"')
      .then(() => document.fonts.ready)
      .then(() => {
        if (disposed) return;
        // Riassegnare la stessa fontFamily fa rimisurare le celle a xterm: l'auto-assegnazione e' voluta.
        // eslint-disable-next-line no-self-assign
        term.options.fontFamily = term.options.fontFamily;
        fit.fit();
      })
      .catch(ignoreError("caricamento del font: il terminale resta con il font di ripiego"));

    // Scrollback: salvato ~5 s dopo l'output (e alla chiusura dell'app, via
    // registerFlush) cosi' un riavvio ripristina la cronologia.
    let dirty = false;
    let saveTimer: ReturnType<typeof setTimeout> | undefined;
    const flush = async () => {
      if (saveTimer !== undefined) {
        clearTimeout(saveTimer);
        saveTimer = undefined;
      }
      if (disposed || !dirty) return;
      dirty = false;
      try {
        const data = serialize.serialize({
          scrollback: SCROLLBACK_LINES,
          excludeAltBuffer: true,
          excludeModes: true,
        });
        if (data.trim() !== "" && !disposed) await api.saveScrollback(tabId, data);
      } catch {
        dirty = true;
      }
    };
    if (!skipScrollbackRef.current) registerFlushRef.current?.(tabId, flush);

    const status = createBusyTracker({
      idleMs: 2000,
      onChange: (busy) => onStatusRef.current?.(tabId, busy),
    });

    // Iniezione del comando di avvio: al primo output della shell
    // (prompt pronto) + breve attesa, con fallback temporizzato per gli
    // avvii freddi che tardano a stampare. Una sola iniezione per tab.
    let injectTimer: ReturnType<typeof setTimeout> | undefined;
    let fallbackTimer: ReturnType<typeof setTimeout> | undefined;
    let injected = false;
    // Da qui in poi lo schermo e' dell'agente (la riga segue il testo quando scorre o va a capo).
    let launchMarker: IMarker | undefined;
    const unregisterHandles = paneHandles.register(tabId, {
      screen: () => {
        const buffer = term.buffer.active;
        return screenLines(buffer, buffer.type === "normal" ? (launchMarker?.line ?? null) : null);
      },
      focusTerminal: () => term.focus(),
      reveal: () => el.closest("[data-pane]")?.scrollIntoView({ block: "nearest" }),
    });
    // Input prodotto prima di conoscere l'id di sessione (soprattutto la
    // risposta di xterm all'ESC[6n iniziale di ConPTY, che blocca la console
    // finche' non riceve risposta): viene tenuto e inviato subito dopo lo spawn.
    let pendingInput = "";
    // Solo trim: il comando e' gia' limitato alla fonte e quello di ripristino
    // (`--resume <id>`) puo' superare il tetto senza dover essere troncato.
    const wantedCommand = pendingCommandRef.current.trim();

    const injectLaunch = () => {
      if (injected || disposed) return;
      const s = sessionRef.current;
      if (s === 0 || !shouldInjectLaunch(wantedCommand)) return;
      injected = true;
      // Sessione ripresa dopo un rimontaggio: il comando potrebbe essere gia' partito.
      if (!lease?.claimLaunch()) {
        onLaunchedRef.current?.(tabId);
        return;
      }
      // L'agente del tab può riscrivere la riga (es. per collegare il TUI al server della chat).
      void resolveLaunchCommand(wantedCommand, (command) => api.chatLaunchCommand(tabId, command))
        .then((command) => {
          if (!disposed) launchMarker = term.registerMarker(0);
          return api.ptyWrite(s, buildLaunchInput(command));
        })
        .then(() => {
          if (disposed) return;
          onLaunchedRef.current?.(tabId);
          settleChatLaunch(tabId);
        })
        // Tab chiuso mentre si attendeva la riga: la scrittura fallisce e non e' un errore da mostrare.
        .catch((e) => {
          if (!disposed && !settleChatLaunch(tabId, e)) report("avvio del comando nel terminale", e);
        });
      status.markEnter();
    };

    const titleDisp = term.onTitleChange((t) => {
      const next = sanitizeTerminalTitle(t);
      if (next !== null) onTitleRef.current?.(tabId, next);
    });

    term.onData((data) => {
      const s = sessionRef.current;
      if (s !== 0) void api.ptyWrite(s, data).catch((e) => report("scrittura sul terminale", e));
      else pendingInput += data;
      const enter = data.includes("\r") || data.includes("\n");
      if (enter) status.markEnter();
      // Le risposte automatiche del terminale (focus, CPR...) non sono input.
      if (!isTerminalReply(data)) onInputRef.current?.(tabId, enter);
    });

    // Copia/incolla da tastiera: xterm non li gestisce da solo (senza
    // questo handler Ctrl+C arriva alla shell come SIGINT anche con testo
    // selezionato e Ctrl+V non legge gli appunti). Ritornare false blocca
    // l'invio del tasto al PTY; term.paste() riusa onData qui sopra.
    term.attachCustomKeyEventHandler((e) => {
      if (e.type !== "keydown") return true;
      // Dal riquadro sotto la chat si esce con F6: Esc serve alla CLI.
      if (e.key === "F6" && peekShownRef.current) {
        e.preventDefault();
        paneHandles.of(tabId).focusComposer?.();
        return false;
      }
      const action = clipboardKeyAction(e, term.hasSelection());
      if (action === "copy") {
        const sel = term.getSelection();
        if (sel !== "") void writeText(sel).catch((e) => report("copia negli appunti", e));
        return false;
      }
      if (action === "paste") {
        // Nel percorso normale xterm annulla l'evento (preventDefault):
        // ritornare false salta anche quell'annullamento, quindi senza
        // queste due righe il browser fa partire l'evento `paste` nativo e
        // il testo viene incollato due volte (evento nativo + term.paste).
        e.preventDefault();
        e.stopPropagation();
        void (async () => {
          let text = "";
          try {
            text = await readText();
          } catch {
            // Appunti non testuali (es. sola immagine): text resta "".
          }
          if (disposed) return;
          const resolved = resolvePasteAction(text);
          if (resolved.kind === "paste") {
            term.paste(resolved.text);
            return;
          }
          // Nessun testo (es. immagine copiata): inoltra Ctrl+V grezzo al
          // PTY, come faceva xterm prima della v0.3.1, così la CLI (Claude Code ecc.)
          // lo gestisce leggendo l'immagine dagli appunti di sistema. Se
          // l'agente del tab ha un tasto proprio (profilo di input, es.
          // Alt+V di Claude Code su Windows) si invia quello.
          const s = sessionRef.current;
          if (s !== 0) {
            void api
              .ptyWrite(s, imagePasteSeqRef.current ?? resolved.key)
              .catch((e) => report("incolla nel terminale", e));
          }
        })();
        return false;
      }
      return true;
    });

    const initialCols = term.cols;
    const initialRows = term.rows;

    // Le metriche della cella dipendono dal font: se il font si assesta dopo
    // il primo fit(), righe/colonne risultano stale. Questo refit riallinea
    // xterm e PTY; se scatta prima dello spawn viene saltato e ci pensa il
    // refit post-spawn qui sotto (i due coprono entrambi gli ordini).
    document.fonts.ready
      .then(() => fitBatch.schedule(fitTarget))
      .catch((e) => report("riallineamento del terminale al font", e));

    void (async () => {
      try {
        // Ripristino: cronologia salvata + separatore PRIMA dello spawn, cosi'
        // l'output della nuova shell le segue.
        if (restoreRef.current) {
          let saved: string | null = null;
          try {
            saved = await api.loadScrollback(tabId);
          } catch {
            // nessuna cronologia: resta il solo separatore
          }
          if (disposed) return;
          const text = `${saved ? saved + "\r\n" : ""}\x1b[2m${RESTORE_SEPARATOR}\x1b[0m\r\n`;
          await new Promise<void>((resolve) => term.write(text, resolve));
          if (disposed) return;
        }
        const onEvent = (e: PtyEvent) => {
          if (disposed) return;
          if (e.kind === "exit") {
            status.markIdle();
            if (!settleChatLaunch(tabId, new Error("Il terminale è terminato durante l'avvio."))) {
              onExitRef.current(tabId);
            }
            return;
          }
          term.write(e.data);
          status.markOutput();
          if (!skipScrollbackRef.current) dirty = true;
          if (!skipScrollbackRef.current && saveTimer === undefined) {
            saveTimer = setTimeout(() => {
              saveTimer = undefined;
              void flush();
            }, SCROLLBACK_SAVE_MS);
          }
          if (!injected && injectTimer === undefined && shouldInjectLaunch(wantedCommand)) {
            injectTimer = setTimeout(injectLaunch, LAUNCH_AFTER_OUTPUT_MS);
          }
        };
        // Sessione ancora aperta del tab (rimontaggio) ripresa, altrimenti una
        // nuova con un canale dedicato: riceve solo il suo output, anche quello
        // emesso prima che ptySpawn ritorni (prompt iniziale).
        lease = ptyKeeper.attach(tabId, onEvent, (deliver) => {
          const channel = new Channel<PtyEvent>();
          channel.onmessage = deliver;
          return api.ptySpawn(workspaceId, tabId, initialCols, initialRows, channel, cwdRef.current);
        });
        const adopted = lease.adopted;
        const id = await lease.session;
        // Smontato nel frattempo: la sessione e' gia' rilasciata (si chiude, o la riprende chi rimonta).
        if (disposed) return;
        sessionRef.current = id;
        if (pendingInput !== "") {
          void api.ptyWrite(id, pendingInput).catch((e) => report("scrittura sul terminale", e));
          pendingInput = "";
        }
        // Lo spawn e' avvenuto con la dimensione iniziale: e' gia' quella nota al
        // pty. Una sessione ripresa ha quella del terminale precedente: il
        // primo syncSize la riallinea.
        lastSizeRef.current = adopted
          ? { session: 0, cols: 0, rows: 0 }
          : { session: id, cols: initialCols, rows: initialRows };
        if (shouldInjectLaunch(wantedCommand)) {
          fallbackTimer = setTimeout(injectLaunch, LAUNCH_FALLBACK_MS);
        }
        // Recupera eventuali resize avvenuti prima dello spawn (il
        // ResizeObserver li ignora finché la sessione è 0): riadatta xterm
        // al contenitore reale e risincronizza il PTY.
        fitBatch.schedule(fitTarget);
      } catch (err) {
        if (disposed) return;
        settleChatLaunch(tabId, err);
        term.writeln(`\x1b[1;31m${String(err)}\x1b[0m`);
      }
    })();

    const ro = new ResizeObserver(() => fitBatch.schedule(fitTarget));
    ro.observe(el);

    return () => {
      disposed = true;
      registerFlushRef.current?.(tabId, null);
      if (saveTimer !== undefined) clearTimeout(saveTimer);
      ro.disconnect();
      fitBatch.cancel(fitTarget);
      fitTargetRef.current = null;
      if (injectTimer !== undefined) clearTimeout(injectTimer);
      if (fallbackTimer !== undefined) clearTimeout(fallbackTimer);
      unregisterHandles();
      titleDisp.dispose();
      status.dispose();
      sessionRef.current = 0;
      lease?.release();
      term.dispose();
      termRef.current = null;
    };
    // `tabId` e' la chiave React del componente e il workspace di un tab non cambia
    // mai: finche' il terminale e' montato le dipendenze sono costanti, quindi
    // l'effetto gira una volta sola (un cambio ucciderebbe il pty).
  }, [tabId, workspaceId, terminalEnabled]);

  // Quando il pannello torna visibile, riadatta il terminale alla dimensione reale.
  useEffect(() => {
    if (active && fitTargetRef.current) fitBatch.schedule(fitTargetRef.current);
  }, [active]);

  // Con la chat mostrata la tastiera e' del composer: xterm resta montato ma inerte, a meno che
  // non si veda nel riquadro sotto la chat (lo stesso elemento, piu' basso).
  const hostInertRef = useInertRef(chatShown && !peekShown);
  const trackTerminalFocus = useReturnFocus(tabId, chatShown && focused, peekShown);
  const switcher = useMemo(
    () =>
      chatAgentId !== null && !pendingLaunch && onPaneViewChange
        ? { current: paneView, onChange: (view: PaneView) => onPaneViewChange(tabId, view) }
        : undefined,
    [chatAgentId, pendingLaunch, paneView, onPaneViewChange, tabId],
  );

  // La tastiera va solo al pannello attivo della vista aperta; tornando al terminale (chatShown
  // cambia), o passando fra dashboard e workspace con lo stesso pannello attivo, xterm la riprende.
  useEffect(() => {
    if (!focused || !active || chatShown) return;
    const id = requestAnimationFrame(() => termRef.current?.focus());
    return () => cancelAnimationFrame(id);
  }, [focused, active, chatShown, inDashboard]);

  const style: React.CSSProperties =
    active && rect
      ? {
          display: "block",
          left: `${rect.left}%`,
          top: `${rect.top}%`,
          width: `${rect.width}%`,
          height: `${rect.height}%`,
        }
      : { display: "none" };

  return (
    <div
      className="absolute p-[3px]"
      data-pane={tabId}
      role={project && "group"}
      aria-label={project && `${project.name}, ${label}`}
      style={style}
      onDragOver={(e) => {
        e.preventDefault();
        e.dataTransfer.dropEffect = "move";
        onPaneDragOver(tabId);
      }}
      onDragLeave={(e) => {
        if (!e.currentTarget.contains(e.relatedTarget as Node | null)) onPaneDragLeave(tabId);
      }}
      onDrop={(e) => {
        e.preventDefault();
        onPaneDrop(tabId);
      }}
    >
      <div
        className={cn(
          "terminal-pane @container relative flex h-full w-full flex-col overflow-hidden rounded-lg border bg-base",
          focused ? "border-primary" : waiting ? "border-status-attention" : "border-border",
          // Fra tanti terminali un bordo sottile non basta a dire chi riceve i tasti.
          inDashboard && focused && "ring-1 ring-primary",
          dropTarget && "border-dashed border-primary",
        )}
        data-focused={focused}
        onMouseDown={(e) => {
          onActivate(tabId);
          // Un clic nel pannello destro (editor, campi) tiene il fuoco dove e': non va al terminale.
          const inSidePanel = e.target instanceof Element && e.target.closest("[data-side-panel]") !== null;
          if (!chatShown && !inSidePanel) termRef.current?.focus();
        }}
      >
        <PaneHeader
          tabId={tabId}
          label={label}
          prefix={labelPrefix}
          project={project}
          focused={focused}
          status={paneStatus}
          automation={automation}
          intake={intake}
          usage={usage}
          branch={branch}
          view={switcher}
          peekOpen={switcher && chatShown ? peekOpen : undefined}
          agentName={sessionMeta?.agentName}
          startedAt={sessionMeta?.startedAt}
          changes={sessionMeta?.changes}
          panelOpen={sessionMeta?.panelOpen}
          onTogglePanel={sessionMeta?.onTogglePanel}
          maximized={maximized}
          onToggleMaximize={() => onToggleMaximize(tabId)}
          onClose={() => onClose(tabId)}
          onDragStart={(e) => {
            e.dataTransfer.setData("text/plain", tabId);
            e.dataTransfer.effectAllowed = "move";
            onPaneDragStart(tabId);
          }}
          onDragEnd={onPaneDragEnd}
        />
        <div className="flex min-h-0 flex-1">
          {/* L'host di xterm non deve avere padding: FitAddon misura il
              contenitore e una riga/colonna in più finirebbe fuori vista. */}
          <div className="relative min-h-0 min-w-0 flex-1">
            <div
              ref={hostInertRef}
              data-terminal-host={tabId}
              className={cn("py-1 pl-2", peekShown ? "absolute inset-x-0 bottom-0 top-[calc(52%+1.75rem)]" : "h-full")}
              {...trackTerminalFocus}
            >
              <div ref={containerRef} className="h-full w-full" />
            </div>
            {chatShown && (
              <div className={cn("absolute inset-x-0 top-0 bg-base", peekShown ? "h-[52%]" : "bottom-0")}>
                <ChatView
                  tabId={tabId}
                  agentId={chatAgentId}
                  prelaunch={pendingLaunch}
                  starting={starting}
                  focused={focused}
                  active={active}
                  awaitingAnswer={awaitingAnswer}
                  info={chatInfo}
                />
              </div>
            )}
            {peekShown && <TerminalPeekBar tabId={tabId} agentName={chatInfo?.agentName ?? "questa sessione"} />}
          </div>
          {sidePanel && (
            <aside
              aria-label="Pannello della sessione"
              data-side-panel
              style={{ width: `${sidePanelWidth}%` }}
              className="flex min-h-0 min-w-[280px] max-w-[75%] flex-shrink-0 flex-col border-l bg-background"
            >
              {sidePanel}
            </aside>
          )}
        </div>
        {dropTarget && (
          <div className="pointer-events-none absolute inset-0 flex items-center justify-center bg-primary/[0.06] text-xs text-primary">
            Rilascia qui per spostare
          </div>
        )}
      </div>
    </div>
  );
}

/**
 * Memoizzato senza comparatore: le prop sono tutte stabili (valori primitivi,
 * oggetti derivati con `useMemo` da `TerminalPane`, callback di modulo), quindi
 * il confronto per identita' basta a ridisegnarlo solo quando cambia qualcosa.
 */
export default memo(TerminalView);
