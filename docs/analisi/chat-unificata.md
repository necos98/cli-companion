# Chat unificata per i coding agent (interruttore Terminale | Chat) — analisi e raccomandazione

> Solo analisi: nessuna modifica al codice dell'app in questo task.
> Ambiente verificato il 2026-12-03 su Windows 11: Claude Code **2.1.335**,
> OpenCode **2.4.0** (`opencode-ai`, binario `opencode.exe`), Pi **1.6.0**
> (`@earendil-works/pi-coding-agent`). Gli esperimenti sono stati fatti in
> `F:\Temp\claude\chatexp\` (fuori dal repo) e sono descritti nella sezione 7.
> I path dei pacchetti npm si intendono sotto `C:\Users\jacob\AppData\Roaming\npm\node_modules\`.
> Concept visivo: `docs/design/nuova-ui-mockup.html`, schermata 6.

## Sintesi

- **"Stessa sessione" in Terminale e in Chat si può avere per tutti e tre gli
  agenti**, ma con tre meccanismi diversi e con fedeltà diverse:
  - **OpenCode: fedeltà piena, architettura "server condiviso"** [provato]. Il
    TUI di OpenCode 2.x è già un client HTTP di un server (`opencode serve`). Se
    l'app avvia un server privato per il tab, il TUI nel PTY
    (`opencode --server <url> --session <id>`) e la chat (API HTTP + SSE) sono
    due client dello stesso server e della stessa sessione. L'esperimento ha
    mostrato in streaming testo, ragionamento, tool, `permission.asked` e la
    risposta al permesso via HTTP. Un secondo client (`opencode run --server …
    -s <id>`) ha scritto nella stessa sessione.
  - **Pi: fedeltà alta, architettura "specchio dall'estensione"** [documentato].
    La nostra estensione gira *dentro* il processo del TUI e riceve gli stessi
    eventi del modo RPC: `message_update` con i delta, `tool_execution_*`,
    `agent_settled`. Può anche iniettare messaggi (`pi.sendUserMessage`) e
    interrompere (`ctx.abort()`). Pi non permette a un secondo client di
    collegarsi a un TUI già avviato. Il modo RPC (`--mode rpc`) è un processo
    *senza* TUI, quindi non serve per la "stessa sessione".
  - **Claude Code: fedeltà buona ma non piena, architettura "specchio da hook +
    transcript"** [documentato + provato]. Nessuna interfaccia pubblica permette
    a un client strutturato di collegarsi a una sessione interattiva locale.
    `stream-json` esiste solo con `-p`, e due processi sulla stessa sessione
    perdono messaggi. La chat si ricostruisce così:
    - gli **hook** (contratto pubblico: prompt, tool con input/output
      strutturati e patch, fine turno con testo finale, permessi);
    - la **lettura del transcript JSONL**, per il testo intermedio e il
      ragionamento. Il suo formato è dichiarato *interno e instabile*, quindi
      serve un lettore tollerante.

    Non c'è streaming per token. I permessi diventano card con Consenti/Nega
    grazie all'hook `PermissionRequest`, che può restituire una decisione.
- **Raccomandazione**:
  1. un **modello di messaggi comune** (`ChatItem`/`ChatEvent`) e un **nuovo
     contratto neutro `ChatBridge`** nei contratti degli agenti, con una sessione
     di chat per tab gestita dal core e spedita al frontend su un `Channel` Tauri
     per tab (come il PTY);
  2. **prima OpenCode** (fedeltà piena, l'interruttore arriva subito);
  3. **poi Pi**, con un canale persistente dall'estensione all'app tramite un
     processo ponte `cli-companion --chat-bridge`;
  4. **poi Claude Code** in due passi: prima lettura e invio messaggi, poi le
     card di permesso con l'hook bloccante;
  5. infine le sessioni dei **worker automatici** e **WSL**.
- **Stima complessiva**: 6 task di implementazione più la review, circa 15–22
  giorni-sviluppatore. Il rischio maggiore è l'instabilità dei formati: l'API
  HTTP di OpenCode si dichiara "Experimental" (v0.0.1) e il transcript di Claude
  Code è "internal".

---

## 1. Canali strutturati di ogni agente

### 1.1 Claude Code 2.1.335

| Canale | Cosa espone | Stabilità | Prova |
| --- | --- | --- | --- |
| **Hook** (plugin `agents/claude_code/plugin.rs`) | 34 eventi, tra cui `UserPromptSubmit` (prompt), `PreToolUse`/`PostToolUse` (`tool_name`, `tool_input`, `tool_use_id`, `tool_response` strutturato: per `Edit`/`Write` contiene `structuredPatch`, per Bash `stdout`/`stderr` e `bashEditDiff`), `PermissionRequest` (con **decisione** `allow`/`deny`, `updatedInput`, `message`, `interrupt`), `Notification` (`permission_prompt`, `idle_prompt`, `elicitation_dialog`), `Stop` (con `last_assistant_message`), `SessionStart`/`SessionEnd`, `TaskCreated`/`TaskCompleted`, `MessageDisplay` | Contratto pubblico documentato | <https://code.claude.com/docs/en/hooks> (sezioni "PermissionRequest decision control", "PostToolUse input", tabella eventi). Timeout predefinito di un hook `command`: 600 s. Il nostro plugin usa oggi 10 s (`plugin.rs:23`) |
| **Transcript JSONL** (`transcript_path` negli hook, `~/.claude/projects/<progetto>/<id>.jsonl`) | Messaggi `user`/`assistant` con blocchi `text`, `thinking`, `tool_use`, `tool_result`, più `toolUseResult` strutturato. Scritto un blocco per riga (`apiBlockIndex`) e **non per token** | **Interno**: "The entry format is internal to Claude Code and changes between versions" | <https://code.claude.com/docs/en/sessions#where-transcripts-are-stored>. Esperimento 7.3: in 40 transcript locali ci sono ~14 tipi di riga, molti interni (`api-request`, `atis-latch`, `session-owner`…). La doc hook avverte che il file "may lag the in-memory conversation" |
| **`-p --output-format stream-json`** (+ `--input-format stream-json`, `--include-partial-messages`, `--replay-user-messages`, `--include-hook-events`) | Stream completo: `system/init` (con `capabilities`), `stream_event` (delta di token), `assistant`, `user`, `result`, `system/api_retry`, `permission_denied`. I permessi passano da un host (`--permission-prompt-tool` o `canUseTool` dell'Agent SDK) | Pubblico (Agent SDK). Funziona **solo con `-p`**, cioè senza TUI | <https://code.claude.com/docs/en/headless>, esperimento 7.3 |
| **`--resume <id>`** | Riprende una sessione da un altro processo | Pubblico. "If you resume the same session in two terminals or two `claude -p` runs at the same time, both write to one transcript. … messages from one of them can be missing" | <https://code.claude.com/docs/en/sessions#branch-a-session> |
| **Sessioni in background** (`--bg`, `claude attach`, `claude agents --json`, `claude logs`) | Una sessione gira senza terminale e un TUI vi si collega; `logs` dà solo l'output testuale | Pubblico, ma solo TUI (nessun flusso strutturato verso terzi) | `claude attach --help`, `claude agents --help` |
| **`messaging_socket_path`** nel `system/init` | Una named pipe per sessione (`\\.\pipe\LOCAL\cc-msg-…`) | **Non documentata**: non va usata | Esperimento 7.3 |
| **Agent SDK** (TS/Python) | Stesso motore di `-p`, callback `canUseTool`, interrupt | Pubblico | <https://code.claude.com/docs/en/agent-sdk/overview> |

**Conclusione per Claude Code.** Il flusso strutturato completo esiste solo
per un processo *senza TUI*. Una sessione interattiva espone verso l'esterno
gli hook (pubblici, ma a granularità di tool e di turno) e il transcript
(completo, ma con formato interno).

### 1.2 OpenCode 2.4.0

| Canale | Cosa espone | Stabilità | Prova |
| --- | --- | --- | --- |
| **`opencode serve`** (API HTTP v2 + SSE) | 160+ route OpenAPI (`/openapi.json`). Tra queste: `POST /api/session`, `POST /api/session/{id}/prompt`, `GET /api/session/{id}/message`, `POST /api/session/{id}/interrupt`, `POST /api/session/{id}/command`, `GET/POST /api/session/{id}/permission[/{req}/reply]` (`once`/`always`/`reject`), `/api/session/{id}/form` (domande), `/api/session/{id}/diff`, `GET /api/event` (SSE). Gli eventi coprono `session.text.delta`, `session.reasoning.delta`, `session.tool.called/progress/success/failed`, `permission.asked/replied`, `form.created`, `session.execution.started/succeeded/failed/interrupted`, `session.usage.updated`, `session.compaction.*` | `info.description`: **"Experimental HttpApi surface"**, `version: 0.0.1` | Esperimento 7.1 |
| **Autenticazione del server** | HTTP Basic `opencode:<password>`. La password è generata e stampata, oppure presa da `OPENCODE_SERVER_PASSWORD` | Comportamento osservato, non documentato nell'help | Esperimento 7.1: `Bearer` → 401, Basic → 200, con la variabile la password non viene stampata |
| **TUI come client** | `opencode --server <url>` ("Connect to a server URL instead of the background service"), `--session/-s <id>`. Senza flag il TUI usa il servizio condiviso per utente; con `--standalone` avvia un server privato `serve --stdio` come figlio | Pubblico (help) | `opencode --help`; `docs/wiki/integrare-un-coding-agent.md:971-987` |
| **Plugin TS** (`agents/opencode/plugin.ts`) | Eventi SDK (`session.created`, `permission.asked`, …) nel processo **server** | Pubblico | wiki :932+ |
| **ACP** (`opencode acp`) | Agent Client Protocol su stdio | Pubblico | `opencode acp --help`. È un processo a sé: non è la sessione del TUI |
| **`opencode run --format json`**, `opencode session export` | JSONL per un run e JSON di una sessione | Pubblico | Esperimento 7.1 |

**Conclusione per OpenCode.** Il server *è* la sessione; TUI e API sono client
alla pari. È il caso ideale.

### 1.3 Pi 1.6.0

| Canale | Cosa espone | Stabilità | Prova |
| --- | --- | --- | --- |
| **Modo RPC** (`pi --mode rpc`) | JSONL su stdin/stdout. Comandi: `prompt`, `steer`, `follow_up`, `abort`, `get_messages`, `get_state`, `get_commands`, `bash`, `compact`, `switch_session`, `fork`… Eventi: `message_start/update/end` (delta `text_delta`, `thinking_delta`, `toolcall_*`), `tool_execution_start/update/end`, `agent_settled`, `queue_update`, `compaction_*`. UI delle estensioni via `extension_ui_request/response` (`select`, `confirm`, `input`, `editor`) | Documentato (`docs/rpc.md`, `rpc-commands.md`, `json.md`, `rpc-extension-ui.md`) | Esperimento 7.2 (`get_state`, `get_commands` risposti) |
| **Modo JSON** (`--mode json -p`) | Stesso flusso di eventi, solo uscita | Documentato (`docs/json.md`) | — |
| **API delle estensioni** (`agents/pi_agent/extension.ts`) | `pi.on(...)` su tutti gli eventi sopra (`message_update`, `tool_execution_*`, `agent_*`, `input`), `tool_call` **bloccante** (`{ block: true, reason }`), `pi.sendUserMessage(content, { deliverAs: "steer" \| "followUp" })` anche con immagini, `ctx.abort()`, `ctx.isIdle()`, `ctx.sessionManager`, `ctx.ui.confirm/select` | Documentato (`docs/extensions.md` :613-1110, :1567-1700) | — |
| **Sessioni JSONL** | Formato documentato (`docs/session-format.md`), versionato | Documentato | Già letto per i token (`pi_agent/session_usage.rs`) |
| **SDK** (`docs/sdk.md`) | In-process Node | Documentato | — |

**Conclusione per Pi.** Pi documenta un flusso strutturato completo, sia in RPC
che dentro l'estensione. Ma RPC e TUI sono **modi esclusivi dello stesso
processo**: `rpc-extension-ui.md` elenca le API TUI che in RPC diventano no-op.
Per avere la stessa sessione bisogna quindi passare dall'estensione caricata
nel TUI.

---

## 2. Architetture per "la stessa sessione" in Terminale e in Chat

### (a) Specchio

Il TUI gira nel PTY come oggi. La chat è ricostruita da eventi o transcript, e
l'input della chat arriva al PTY o a un canale dell'agente.

### (b) Server o headless

L'agente gira in modalità strutturata. La vista Terminale è un TUI client della
stessa sessione.

### (c) Ibrida o passaggio di consegne

Si alterna un processo TUI e un processo headless sulla stessa sessione con
`--resume`, uno alla volta.

### Confronto per agente

| | Claude Code | OpenCode | Pi |
| --- | --- | --- | --- |
| **(a) Specchio** | **Scelta.** Eventi da hook (pubblici) + testo e ragionamento dal transcript (interno). Input: testo nel PTY con il profilo di input esistente. Permessi: hook `PermissionRequest` bloccante. Granularità: blocco e turno, niente token | Possibile (plugin nel server), ma inutile visto (b) | **Scelta.** L'estensione inoltra gli eventi e riceve i comandi. Fedeltà pari a RPC, token compresi |
| **(b) Server / headless** | **Non ottenibile**: nessun TUI si collega a un processo `-p`. `claude attach` vale solo per sessioni `--bg`, che sono TUI senza flusso strutturato per terzi | **Scelta.** `opencode serve` privato per tab + TUI `--server` nel PTY + chat su HTTP/SSE | Non ottenibile: RPC non ha TUI |
| **(c) Passaggio di consegne** | Possibile solo a sessione ferma (chiudi il TUI e avvia `claude -p --resume <id> --input-format stream-json`). Cambiare vista riavvia il processo e perde i permessi "per questa sessione", i job in background e i Monitor. Scartata come primaria | Superflua | Possibile con `--session <id>` (TUI ↔ RPC), stessi difetti. Scartata |

### Comportamenti trasversali, per l'architettura scelta

| Aspetto | OpenCode (b) | Pi (a, estensione) | Claude Code (a, hook + transcript) |
| --- | --- | --- | --- |
| Fedeltà della chat | Piena: delta di testo e ragionamento, tool con stato, diff (`/diff`), permessi, form, uso | Alta: delta, tool con risultati parziali, coda steer/follow-up, compaction | Media: prompt, tool (input/output, patch strutturata), testo finale del turno, ragionamento e testo intermedio dal transcript (in ritardo, best effort). Niente token |
| Latenza | SSE locale (ms) | Pipe locale (ms) | Hook: processo `--notify` per evento (~decine di ms). Transcript: dipende dalla scrittura asincrona (tipicamente < 1 s) |
| Scrivere in un lato | Entrambi i client vedono tutto: il TUI mostra i messaggi della chat e viceversa | Il TUI mostra i messaggi iniettati con `sendUserMessage` come messaggi utente. La chat vede l'input digitato nel TUI (evento `input`/`message_start`) | La chat digita nel PTY: compare nel TUI come se scritto a mano. Mentre l'agente lavora va accodato (Claude Code accetta input in coda) |
| Permessi | `permission.asked` → card → `POST …/permission/{id}/reply` [provato]. Qualunque client collegato può rispondere (esperimento 7.1, punto 4). La card si chiude su `permission.replied` | Pi non chiede permessi (`pi_agent/mod.rs:13`). Le domande delle estensioni (`ctx.ui.confirm`) restano nel TUI; la chat mostra una card "rispondi nel terminale" | `PermissionRequest`: l'hook attende la decisione dell'app. Se la vista attiva è Terminale, l'app risponde subito "nessuna decisione" e compare il dialogo del TUI. Vedi 4.4 |
| Interruzione | `POST /api/session/{id}/interrupt` | `ctx.abort()` dall'estensione | `Esc` scritto nel PTY (quello che fa il tasto nel TUI) |
| Slash command | `GET /api/command` + `POST …/command` | `get_commands` / `sendUserMessage(..., { expandPromptTemplates: true })` | Testo `/comando` nel PTY. La lista viene da `system/init` di un probe o dalle skill note all'app |
| Immagini | `files` in `prompt` | `sendUserMessage([{type:"image",…}])` | Solo come percorso di file nel testo (il TUI incolla immagini solo da clipboard) |

---

## 3. Modello di messaggi comune

Proposta di modello neutro, in Rust con `ts-rs` come gli altri DTO
(`src/bindings/`). La chat è una **lista ordinata di `ChatItem`** aggiornata da
**`ChatEvent` incrementali**. Così ogni adapter può emettere sia il quadro
completo (all'apertura o alla riconnessione) sia i delta.

```text
ChatItem =
  | UserMessage      { id, text, images: [ImageRef], origin: Chat | Terminal | Automation }
  | AssistantText    { id, text, streaming: bool }
  | Reasoning        { id, text, streaming: bool }
  | ToolCall         { id, name, title, input: Json, status: Pending|Running|Done|Error,
                       output: ToolOutput?, diff: [FileDiff]? }
  | PermissionAsk    { id, tool, summary, resources: [String],
                       options: [Once|Always|Reject], state: Open|Answered(by)|Expired }
  | Question         { id, prompt, choices?, answerable_in_chat: bool }
  | Todo             { items: [{ text, status }] }
  | Notice           { level: Info|Warn|Error, text }   // retry, compaction, errori provider
  | TurnEnd          { outcome: Ok|Interrupted|Failed, usage: Usage? }

ChatEvent = Snapshot([ChatItem]) | Upsert(ChatItem) | AppendText { id, delta } | Remove { id }
ChatCommand = Send { text, images } | ReplyPermission { id, decision } | Answer { id, value }
            | Interrupt | RunCommand { name, args }
```

### Mappatura e perdite

| Elemento | Claude Code (hook + transcript) | OpenCode (API v2) | Pi (estensione) |
| --- | --- | --- | --- |
| Messaggio utente | `UserPromptSubmit.prompt` | `Session.Message.User` / evento `session.inbox.*` | `message_start` role `user` |
| Testo assistente (streaming) | Riga `assistant`/`text` del transcript a blocco intero; `Stop.last_assistant_message` come garanzia. **Niente delta** | `session.text.delta` / `.ended` | `message_update.text_delta` / `text_end` |
| Ragionamento | Blocco `thinking` del transcript (può essere vuoto o riassunto) | `session.reasoning.*` | `thinking_delta` / `thinking_end` |
| Tool call input/output | `PreToolUse`/`PostToolUse` (`tool_input`, `tool_response`) | `session.tool.called/progress/success/failed` | `tool_execution_start/update/end` |
| Diff | `tool_response.structuredPatch` (Edit/Write), `bashEditDiff` (Bash, beta) | `GET /api/session/{id}/diff` + contenuto del tool | Argomenti di `edit`/`write` (`oldText`/`newText`) → diff calcolato dall'adapter |
| Permesso | `PermissionRequest` (tool, input, `permission_suggestions`) | `permission.asked` (`action`, `resources`, `save`) | — (Pi non ha permessi) |
| Domanda | `AskUserQuestion` via `PermissionRequest` con `updatedInput` (doc: "AskUserQuestion … need this field") oppure solo nel TUI | `form.created` + `form/{id}/reply` | `ctx.ui.*` dell'estensione: solo nel TUI |
| Todo | `TaskCreated`/`TaskCompleted` o tool `TodoWrite` in `PostToolUse` | Tool `todowrite` (evento tool) | Nessun todo nativo (solo se un'estensione lo fornisce) |
| Errore | `StopFailure`, `PostToolUseFailure`, `Notification` | `session.execution.failed`, `session.retry.scheduled`, `session.tool.failed` | `message_update.error`, `compaction_*`, retry |
| Usage | `SessionUsageReader` esistente (transcript) | `session.usage.updated` | `message_update.usage` |

**Cosa si perde.**
- **Claude Code:** lo streaming per token; il testo intermedio quando cambia il
  formato del transcript (resta il testo finale del turno); le domande
  `AskUserQuestion` finché non c'è la parte 4.4; le immagini incollate.
- **OpenCode:** quasi nulla. Restano fuori le funzioni sperimentali (voice,
  artifacts).
- **Pi:** i dialoghi delle estensioni (`confirm`/`select`), che restano nel TUI,
  e i todo.

---

## 4. Come inserirlo nei contratti senza far nominare un agente al core

### 4.1 Il contratto `ChatBridge`

Si segue lo schema dei contratti esistenti
(`agents/contracts/capabilities.rs:14-96`, pattern di `SessionUsageReader` in
`contracts/session_usage.rs:33-37`):

1. trait in `agents/contracts/chat_bridge.rs`;
2. campo `chat_bridge: Option<&dyn ChatBridge>` in `Capabilities` e variante
   `Capability::ChatBridge` (`"chat-bridge"`). Aggiornare anche `declared()`, che
   per via della destrutturazione esaustiva non compila finché non è
   aggiornato;
3. riga in `conformance.rs`;
4. `Some(self)` nelle integrazioni che lo implementano.

```rust
/// Come un agente rende la propria sessione visibile come chat.
pub trait ChatBridge: Sync {
    /// Ritocco del lancio interattivo: comando, variabili e processi di
    /// supporto (es. il server privato di OpenCode). `None` = lancio invariato.
    fn prepare_launch(&self, ctx: &ChatLaunchContext) -> Result<Option<ChatLaunch>, String>;

    /// Apre la sorgente della chat di un tab; gli eventi vanno in `sink`.
    fn open(&self, ctx: ChatContext, sink: ChatSink) -> Result<Box<dyn ChatSession>, String>;

    /// Traduce un frame grezzo arrivato all'IPC dell'app (hook o estensione)
    /// in eventi della chat. Il core non ne conosce il formato.
    fn decode_frame(&self, frame: &serde_json::Value) -> Vec<ChatEvent>;
}

pub trait ChatSession: Send {
    fn snapshot(&self) -> Result<Vec<ChatItem>, String>;
    fn send(&self, cmd: ChatCommand) -> Result<(), String>;
    fn close(&self);
}
```

Il core vede solo `ChatItem`, `ChatEvent` e `ChatCommand`. HTTP, file e PTY
restano dentro le cartelle delle integrazioni. Le regole di
`agents/architecture.rs` e `tests/architecture.test.mjs:174` restano
rispettate.

Per scrivere nel PTY (Claude Code), l'adapter riceve dal core una capacità
neutra `PtyWriter` (tab → `pty_write`), la stessa usata da
`automation/questions.rs:154-179`. Il core così non sa *cosa* viene scritto.

### 4.2 Flusso degli eventi

```text
 OpenCode:   opencode serve (privato) ──SSE/HTTP──► adapter opencode ─┐
 Pi:         estensione ──stdin/stdout──► cli-companion --chat-bridge ─TCP/IPC─► adapter pi ─┤
 Claude:     hook ──cli-companion --notify (chat frame)──► IPC ─► adapter claude ─┤ + tail transcript
                                                                       ▼
                         chat/hub.rs (per tab: stato ChatItem, dedupe, limiti)
                                                                       ▼
                     Channel<ChatEvent> per tab (come PtyEvent, pty/mod.rs:31-37)
                                                                       ▼
            src/app/chatKeeper.ts (come ptyKeeper) ─► ChatView ◄─ interruttore in PaneHeader.tsx
                                                                       │
            comandi: invoke("chat_send"/"chat_reply_permission"/"chat_interrupt") ─► ChatSession::send
```

- **IPC**: il server (`ipc/server.rs`, TCP su `127.0.0.1`, token
  `CLI_COMPANION_TOKEN`) riceve oggi i payload `--notify`. Si aggiunge un tipo di
  frame `chat`, che il core passa a `decode_frame` dell'integrazione indicata
  nel payload (`agent`, come già fa `NotifyPayload`).
- **Risposte agli hook**: `NotifyReply` (`ipc/wire.rs:139-141`) oggi porta solo
  `block`. Va esteso con un campo neutro `permission: Option<PermissionDecision>`.
  Serve anche un timeout di risposta lungo per quell'evento: oggi
  `REPLY_TIMEOUT` è 4 s (`ipc/client.rs:23`) e il timeout dell'hook è 10 s
  (`plugin.rs:23`).
- **Frontend**:
  - un componente `ChatView` montato accanto al terminale in `TerminalView.tsx`.
    Il pannello nascosto resta montato, come oggi (`TerminalGrid.tsx:51-52`);
  - un interruttore a due stati in `PaneHeader.tsx`, visibile solo se la
    capability `chat-bridge` è dichiarata;
  - lo stato per tab in un `chatKeeper`, che conserva la lista e si ricollega
    al rimontaggio come `src/lib/ptyKeeper.ts`.

  Nel progetto non c'è i18n: i testi vanno in italiano, come il resto della UI.

### 4.3 Specificità di lancio (dentro le integrazioni)

- **OpenCode** (`prepare_launch`):
  1. avvia `opencode serve --hostname 127.0.0.1 --port <libera>` con
     l'ambiente del tab (variabili `CLI_COMPANION_*`, modello in
     `OPENCODE_CONFIG_CONTENT`) e `OPENCODE_SERVER_PASSWORD` casuale;
  2. crea la sessione via API;
  3. il comando del PTY diventa `opencode --server <url> --session <id>`, con la
     password passata nell'ambiente e mai sulla riga di comando.

  Il plugin resta attivo perché il server eredita `CLI_COMPANION_SESSION` e non
  ha `--service` in `argv`, la condizione di `plugin.ts`. L'esperimento 7.1 lo
  conferma: il plugin ha iniettato la continuazione Stop. `--standalone` non
  serve più, perché il server privato lo avvia l'app. La ripresa
  (`opencode/resume.rs`) passa a `--server … --session <id>` sul server del tab.
- **Pi**: il lancio non cambia. L'estensione, se `CLI_COMPANION_SESSION` è
  impostata, avvia **una volta** il figlio `cli-companion --chat-bridge pi` e
  gli scrive gli eventi in JSONL su stdin; da stdout legge i comandi
  (`send`/`interrupt`). Si usa un processo ponte invece di un socket aperto da
  Node verso `127.0.0.1` perché in WSL (rete NAT) il loopback della distro non è
  quello di Windows. L'exe Windows avviato dall'interop raggiunge invece l'app
  come fanno già gli hook `--notify`.
- **Claude Code**: il lancio non cambia. Il plugin aggiunge gli hook
  `UserPromptSubmit`, `PreToolUse`, `PostToolUse` e `PostToolUseFailure` con
  `--notify chat …`, in forma exec come gli esistenti (`plugin.rs:50-70`).
  L'adapter legge in coda il transcript da `transcript_path`, risolto per WSL da
  `resolve_transcript_path` (`claude_code/session_usage.rs:195-202`).

### 4.4 Permessi di Claude Code dalla chat

L'hook `PermissionRequest` esiste già (`plugin.rs:66`) e oggi non decide.
Nuovo comportamento:

1. il `--notify permission-request` attende la risposta dell'app (timeout
   dell'hook alzato, ad esempio 300 s);
2. se il tab è in vista **Terminale**, o la chat non è aperta, l'app risponde
   subito senza decisione e il TUI mostra il suo dialogo, come oggi;
3. se il tab è in vista **Chat**, l'app mostra la card:
   - Consenti → `{"hookSpecificOutput":{"hookEventName":"PermissionRequest","decision":{"behavior":"allow"}}}`;
   - Nega → `behavior: "deny"` con `message`;
   - se l'utente torna al Terminale, o scade il tempo, l'app rilascia l'hook
     senza decisione e il dialogo compare nel TUI.

Nota: i tab interattivi di Claude Code partono con
`--dangerously-skip-permissions` (`claude_code/mod.rs:33`). Lì le card di
permesso compaiono di rado. Servono soprattutto ai worker con
`--permission-mode` (`claude_code/automation.rs:12-49`).

---

## 5. Vincoli dell'ambiente

- **Windows**:
  - tutto il proposto funziona su Windows: esperimenti 7.1–7.3 su Windows 11;
  - il server OpenCode è un processo figlio dell'app, va terminato alla
    chiusura del tab, con un job object o kill del process tree come per il PTY;
  - le porte vanno scelte libere e legate a `127.0.0.1`.
- **WSL**:
  - **Claude Code**: hook e transcript sono già gestiti in WSL (interop + path
    `\\wsl.localhost\…`).
  - **Pi**: il processo ponte `cli-companion --chat-bridge` è un exe Windows
    avviato dall'interop, come `--notify` oggi.
  - **OpenCode**: il server gira nella distro. L'app deve raggiungerlo:
    - con il port forwarding `localhost` di WSL2 (attivo di default in modalità
      NAT; **da verificare** con un bind su `127.0.0.1` della distro);
    - oppure con la rete "mirrored".

    In alternativa resta solo la vista Terminale (degradazione dichiarata).
    Va in un task a parte (T6).
- **Worker automatici**: anche i worker girano in tab PTY
  (`automation/host.rs:298-299`, il comando viene scritto nel tab). La chat
  quindi si apre allo stesso modo:
  - per **Claude Code** e **Pi** non cambia nulla nel lancio;
  - per **OpenCode** anche `automation.rs` deve passare dal server privato del
    tab (oggi `opencode --standalone --prompt …`), con il prompt inviato via
    `POST …/prompt` invece che sulla riga di comando. Questo elimina anche i
    limiti di quoting del prompt.

  La chat dei worker è soprattutto in lettura. Le risposte alle domande dei
  worker continuano a passare da `automation/questions.rs`. Le card di permesso
  dei worker Claude seguono la 4.4.
- **Proxy Headroom**:
  - nessun impatto per Claude Code e Pi: stesso processo, stesse variabili
    (`headroom/launch.rs:80`, `claude_code/proxy_routing.rs`,
    `pi_agent/proxy_routing.rs`);
  - OpenCode oggi non ha `ProxyRouting` (`opencode/mod.rs:106`). Se lo avrà,
    le variabili andranno date al **server**, che fa le chiamate al modello, e
    non al TUI.
- **Permessi di OpenCode con più client**: nell'esperimento 7.1 (punto 4) il
  client `opencode run` ha stampato `permission requested:
  cli-companion_get_task (*); auto-rejecting`. Le regole di permesso vivono
  quindi nel server, e **qualunque client collegato può rispondere** a una
  richiesta. Con TUI e chat collegati, risponde chi arriva prima. Il TUI
  interattivo non risponde da solo (lo fa solo `run`), ma la chat deve chiudere
  la card quando arriva `permission.replied` da un altro client.
- **Sicurezza**:
  - **Server OpenCode**: bind solo `127.0.0.1`, password casuale (≥ 32 byte)
    per tab in `OPENCODE_SERVER_PASSWORD`, mai su `argv` né nei log, nessun
    `--cors`. L'API espone `fs/read`, `experimental.fs.write`, `pty.create`:
    chiunque abbia la password ha i poteri dell'agente, quindi la password non
    deve mai lasciare il processo Rust (il frontend usa comandi Tauri, non
    parla HTTP con il server).
  - **Testo dalla chat al PTY** (Claude Code):
    - va normalizzato e incapsulato in bracketed paste;
    - i caratteri di controllo e le sequenze ESC vanno rimossi, altrimenti un
      testo incollato potrebbe premere tasti nel TUI (ad esempio confermare
      un dialogo);
    - va limitata la lunghezza.
  - **Rendering**: testo, output dei tool e diff sono input non fidato, da
    mostrare come testo e markdown **senza HTML grezzo** (XSS nel webview
    Tauri) e con i link aperti solo tramite il plugin opener, previa conferma.
  - **Permessi**: una decisione `allow` parte solo da un clic esplicito
    dell'utente, mai di default. `always`/`updatedPermissions` vanno mostrati
    come scelta separata e chiara.
  - **IPC**: i frame `chat` passano dallo stesso controllo del token dei
    `--notify` (`pty/env.rs:53-64`). Le dimensioni vanno limitate (come
    `STDOUT_MAX`/`TEXT_MAX` in `extension.ts`) e così il numero di `ChatItem`
    per tab, con paginazione verso la storia vecchia.

---

## 6. Rischi, incognite e stima

| Rischio | Impatto | Mitigazione |
| --- | --- | --- |
| API HTTP di OpenCode "Experimental" v0.0.1: route ed eventi possono cambiare | Alto | Adapter isolato e tollerante (campi sconosciuti ignorati), versione maggiore controllata da `opencode/version.rs`, test su fixture SSE registrate, degradazione a sola vista Terminale se `/api/info` non risponde come atteso |
| Formato del transcript di Claude Code dichiarato interno | Medio | Usare il transcript solo per arricchire (testo intermedio, ragionamento). La struttura portante viene dagli hook pubblici. Fixture per versione e fallback a `Stop.last_assistant_message` |
| Hook `PermissionRequest` bloccante: timeout e corse tra TUI e chat | Medio | Rilascio immediato in vista Terminale, timeout esplicito, test sul gate (`ipc/gate.rs`) |
| Ordine degli eventi di Claude (hook concorrenti + transcript in ritardo) | Medio | Chiave `tool_use_id`/`uuid` e upsert idempotenti nell'hub |
| Il TUI di OpenCode con `--server` + password in env: provato solo con `opencode run`, non con il TUI interattivo | Medio | **Fase 0 del T1**: prova manuale nel PTY dell'app prima di scrivere l'adapter |
| WSL + server OpenCode (raggiungibilità della porta) | Medio | Task separato (T6), degradazione dichiarata |
| Consumo di risorse: un server OpenCode per tab | Basso | Avviato solo per i tab OpenCode, chiuso con il tab |
| L'input della chat mentre il TUI di Claude ha un dialogo aperto | Basso | Chat in sola lettura mentre c'è un `needs-input` aperto (stato già noto in `src/lib/agents.ts`) |

**Incognite da chiudere nei task:**
1. il comportamento esatto del TUI OpenCode collegato a un server esterno
   (ripresa, chiusura, `--session` inesistente);
2. il contenuto dell'hook `MessageDisplay` di Claude Code, che la doc descrive
   come "runs while assistant message text streams". Se portasse il testo
   eviterebbe il transcript. Da verificare nel T3;
3. il forwarding WSL.

**Stima** (giorni-sviluppatore, inclusi test e documentazione):

| Task | Giorni |
| --- | --- |
| T1 Fondamenta + OpenCode con interruttore | 5–7 |
| T2 Pi | 2–3 |
| T3 Claude Code lettura e invio | 3–4 |
| T4 Claude Code card di permesso | 1–2 |
| T5 Worker automatici | 2–3 |
| T6 WSL | 1–2 |
| T7 Review | 1 |
| **Totale** | **15–22** |

---

## 7. Esperimenti

Tutti in `F:\Temp\claude\chatexp\`, fuori dal repo. Le variabili
`CLI_COMPANION_*` della sessione di lavoro sono state tolte con `env -u` (tranne
dove indicato).

### 7.1 OpenCode 2.4.0: server, SSE, permessi, secondo client

1. `opencode serve --port 47811 --hostname 127.0.0.1` → `Server listening on
   http://127.0.0.1:47811` e `server password …` stampata.
   - `/openapi.json` senza credenziali: 401.
   - Con `Authorization: Bearer`: 401.
   - Con Basic `opencode:<password>`: 200.

   OpenAPI: `info.description = "Experimental HttpApi surface for selected
   instance routes."`, `version 0.0.1`, 541 schemi.
2. `curl -N /api/event` (SSE) in background, poi `POST /api/session` (modello
   gratuito `opencode/big-pickle`) e `POST /api/session/{id}/prompt` con *"Create
   a file hello.txt…"*. Eventi ricevuti, in ordine:
   - `session.execution.started`, `session.step.*`, `session.reasoning.delta`
     (×6), `session.tool.input.started/ended`;
   - `session.tool.called` (`input: {path:"hello.txt", content:"ciao"}`),
     `session.tool.success`;
   - `session.text.delta`, `session.text.ended` (`"OK"`),
     `session.usage.updated`, `session.execution.succeeded`.

   Il file è stato creato.
3. Server riavviato con
   `OPENCODE_CONFIG_CONTENT='{"permissions":[{"action":"*","resource":"*","effect":"ask"},{"action":"read","resource":"*","effect":"allow"}]}'`
   e `OPENCODE_SERVER_PASSWORD=exp-pass-123`.
   - La password non viene più stampata e Basic con quella password → 200.
   - Prompt: *"Use the bash tool to run: echo hi > perm.txt"*.
   - Evento `permission.asked`:
     `{"id":"per_…","action":"shell","resources":["echo hi > perm.txt"],"save":["echo *"],"source":{"type":"tool",…}}`.
     La richiesta compare anche in `GET /api/session/{id}/permission`.
   - `POST …/permission/{id}/reply {"decision":"once"}` →
     `permission.replied`, `session.tool.success`,
     `session.execution.succeeded`; `perm.txt` contiene `hi`.
4. `OPENCODE_SERVER_PASSWORD=… opencode run --server http://127.0.0.1:47812 -s
   <id> --format json "Reply with just the word SECOND"` → risposta `SECOND`
   nella **stessa sessione**. `GET /api/session/{id}/message` elenca
   (dal più recente) i messaggi di entrambi i client.
5. Effetto collaterale utile: in questo passo le variabili `CLI_COMPANION_*`
   erano ereditate, e il **plugin cli-companion caricato dal server** ha
   iniettato la sua continuazione Stop ("You ended your turn without calling
   complete_task…"). Prova che plugin e regole vivono nel server, e che col
   server avviato dall'app con l'ambiente del tab le notifiche continuano a
   funzionare.

**Non provato**: il TUI interattivo `opencode --server <url>` (serve un
terminale vero). L'help lo documenta ed è il comportamento predefinito del TUI
verso il servizio condiviso (wiki :971-981).

### 7.2 Pi 1.6.0: modo RPC

`printf '{"id":"1","type":"get_state"}\n{"id":"2","type":"get_commands"}\n' |
pi --mode rpc --no-session --offline` → due `response` con `success: true`:
- stato con modello, `thinkingLevel`, `sessionId`, `isStreaming:false`;
- elenco comandi delle estensioni installate (`websearch`, `curator`, …).

Nessuna chiamata al modello. Lo streaming e i tool sono documentati in
`docs/json.md` e non sono stati provati qui per non consumare credito del
provider.

### 7.3 Claude Code 2.1.335: stream-json e transcript

1. `claude -p "Reply with just: hi" --model haiku --output-format stream-json
   --verbose --include-partial-messages --permission-prompts none` → righe:
   - `system/hook_started`, `system/hook_response`;
   - `system/init` con `claude_code_version: 2.1.335`, `capabilities`
     (es. `interrupt_receipt_v1`, `msg_lifecycle_v1`), `messaging_socket_path`
     (`\\.\pipe\LOCAL\cc-msg-…`, non documentato) e `permissionMode`;
   - `stream_event` (`message_start`, `content_block_delta`, …), `assistant`,
     `rate_limit_event`, `result/success`.
2. Analisi dei 40 transcript più recenti in `~/.claude/projects`:
   - tipi di riga: `assistant`, `user`, `api-request`, `attachment`, `mode`,
     `permission-mode`, `session-owner`, `atis-latch`, `last-prompt`,
     `ai-title`, `api-request-blob`, `tools-used`, `file-history-snapshot`…;
   - `toolUseResult` di Edit con `structuredPatch`, `originalFile`,
     `oldString`/`newString`; di Bash con `stdout`/`stderr`/`interrupted`.

   Un blocco per riga (`apiBlockIndex`), nessun delta di token.

---

## 8. Raccomandazione e piano a fasi

1. **Fase 1, fondamenta + OpenCode (T1).**
   - Modello comune, contratto `ChatBridge`, hub per tab, `Channel` verso il
     frontend, `ChatView` e interruttore in `PaneHeader`.
   - Primo adapter OpenCode con server privato per tab.
   - Fine fase: interruttore funzionante, messaggi, tool con diff, card di
     permesso con Consenti/Nega, interruzione.
2. **Fase 2, Pi (T2).** Canale persistente `--chat-bridge`, adapter Pi,
   messaggi in streaming, tool, invio e interruzione dalla chat.
3. **Fase 3, Claude Code (T3, T4).**
   - Specchio da hook più tail tollerante del transcript, invio tramite PTY,
     interruzione con `Esc`.
   - Poi card di permesso con hook bloccante e rilascio in vista Terminale.
4. **Fase 4, worker e WSL (T5, T6).**
   - Sessioni automatiche OpenCode sul server privato, chat dei worker.
   - Raggiungibilità del server OpenCode in WSL, o degradazione esplicita.
5. **Review finale (T7).**

Ogni task aggiorna nello stesso commit `docs/wiki/integrare-un-coding-agent.md`
(nuovo contratto e sezioni per agente) e `docs/DESIGN.MD`.

## Distinzione verificato / dedotto

**Verificato** (esperimenti 7.1–7.3 o codice del repo):
- OpenCode:
  - API HTTP v2 con Basic auth e `OPENCODE_SERVER_PASSWORD`;
  - eventi SSE di testo, ragionamento, tool e permesso;
  - risposta al permesso via HTTP;
  - secondo client sulla stessa sessione;
  - plugin cli-companion attivo nel server.
- Pi: modo RPC funzionante (`get_state`, `get_commands`).
- Claude Code: tipi di evento di `stream-json`; struttura dei transcript
  locali.
- Repo:
  - assenza di un canale di risposta allow/deny (`ipc/wire.rs:139-141`);
  - tab Claude interattivi con `--dangerously-skip-permissions`.

**Documentato ma non provato qui**:
- Claude Code: decisione dell'hook `PermissionRequest`; campi di `PostToolUse`;
  avvertenze sul transcript e sulla ripresa concorrente.
- Pi: eventi ed API dell'estensione (`sendUserMessage`, `ctx.abort`,
  `tool_call` bloccante); streaming in RPC.
- OpenCode: TUI `--server <url>`.

**Dedotto**:
- il contratto `ChatBridge` e il flusso degli eventi;
- la fattibilità del ponte `--chat-bridge` in WSL (per analogia con
  `--notify`);
- il forwarding della porta del server OpenCode da WSL;
- l'uso di `Esc` e del bracketed paste per Claude Code dalla chat;
- le stime.

---

## Task proposti

> Lo strumento `propose_tasks` non era disponibile in questa sessione: i task
> vanno accodati dall'Intake. Comandi di verifica del progetto
> (`CONTRIBUTING.md:27-35`):
> - da `src-tauri/`: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`,
>   `env -u WSLENV cargo test`;
> - dalla radice: `npm run bindings` (nessun diff), `npm run lint`,
>   `npm run format:check`, `npm run typecheck`, `npm test`.
>
> Insieme a ogni task va passato questo documento
> (`docs/analisi/chat-unificata.md`).

### T1 — `chat-fondamenta-opencode`: interruttore Terminale | Chat e chat unificata su OpenCode

- **Dipendenze**: nessuna.
- **Obiettivo**: nell'intestazione del pannello di un tab OpenCode compare un
  interruttore **Terminale | Chat** che mostra la stessa sessione come TUI o
  come chat. La chat mostra:
  - messaggi utente e assistente con testo in streaming e ragionamento;
  - tool call con input, stato, output e diff;
  - permessi come card Consenti una volta / Consenti sempre / Nega;
  - errori e usage.

  Dalla chat si inviano messaggi e si interrompe l'agente.
- **Contesto**:
  - architettura (b) della sezione 2 e contratto della sezione 4 di questo
    documento;
  - contratti esistenti: `src-tauri/src/agents/contracts/capabilities.rs`
    (pattern `SessionUsageReader`);
  - PTY: `src-tauri/src/pty/mod.rs` (`Channel` per tab);
  - frontend: `src/components/PaneHeader.tsx`, `src/components/TerminalView.tsx`,
    `src/components/workbench/TerminalGrid.tsx`, `src/lib/ptyKeeper.ts`;
  - OpenCode: `agents/opencode/interactive_launch.rs`, `resume.rs`,
    `plugin.ts`, wiki :932+;
  - API verificata nell'esperimento 7.1: Basic auth `opencode:<password>`,
    `OPENCODE_SERVER_PASSWORD`, `/api/event` SSE, `/api/session/{id}/prompt`,
    `/message`, `/interrupt`, `/permission/{id}/reply`, `/diff`.
- **Lavoro**:
  0. **Prova preliminare**: nel PTY dell'app, `opencode --server <url>
     --session <id>` con la password in env si collega e mostra la sessione
     creata via API. Se fallisce, fermarsi e riportare l'esito.
  1. Modello comune `ChatItem`/`ChatEvent`/`ChatCommand` (Rust, `ts-rs`,
     `npm run bindings`) in un modulo core neutro (es. `src-tauri/src/chat/`).
  2. Contratto `ChatBridge` + `Capability::ChatBridge`, `declared()`,
     `conformance.rs`.
  3. Hub per tab: stato, upsert idempotenti, limiti di dimensione. Comandi
     Tauri `chat_open`, `chat_send`, `chat_reply_permission`, `chat_interrupt`,
     `chat_close` con `Channel<ChatEvent>`.
  4. Adapter OpenCode:
     - server privato per tab, avviato dall'app con l'ambiente del tab, legato
       a `127.0.0.1` su porta libera, con password casuale solo in env;
     - lancio TUI `--server … --session …` e ripresa coerente;
     - client SSE con riconnessione;
     - mappatura eventi → `ChatItem`;
     - chiusura del server con il tab;
     - controllo della versione maggiore supportata.
  5. Frontend:
     - interruttore accessibile (gruppo di due pulsanti con `aria-pressed`,
       raggiungibile da tastiera, focus visibile), mostrato solo se
       l'integrazione dichiara `chat-bridge`;
     - `ChatView` con stati di caricamento, errore e vuoto;
     - `chatKeeper`;
     - rendering di markdown senza HTML grezzo, diff come testo;
     - testi in italiano (non c'è i18n).
  6. Documentazione: wiki (nuovo contratto, sezione OpenCode) e
     `docs/DESIGN.MD`.
- **Vincoli**:
  - il core non nomina agenti (`agents/architecture.rs`,
    `tests/architecture.test.mjs`);
  - la password del server non va mai su `argv`, nei log o al frontend;
  - il frontend non parla HTTP col server;
  - il comportamento dei tab Claude Code e Pi resta invariato (nessun
    interruttore);
  - il lancio dei worker OpenCode resta invariato (T5);
  - niente nuove dipendenze se non necessarie: per HTTP/SSE usare quelle già
    presenti nel `Cargo.toml`, o motivarne una mantenuta e diffusa.
- **Fatto quando**:
  - un tab OpenCode nuovo o ripreso mostra l'interruttore;
  - in Chat si vedono i messaggi in streaming e i tool con diff;
  - un messaggio inviato dalla chat compare anche nel TUI, e viceversa;
  - una card di permesso risponde e sblocca l'agente;
  - Interrompi ferma il turno;
  - chiudendo il tab il server termina.
- **Verifica**:
  - tutti i comandi di verifica sopra;
  - test Rust dell'adapter su fixture SSE registrate (mappatura, eventi
    sconosciuti ignorati, riconnessione);
  - test dell'hub (upsert, limiti);
  - test `node --test` del `chatKeeper` e della logica di stato della chat;
  - `cargo test conformance`;
  - prova manuale nell'app con un modello gratuito `opencode/*`, descritta nel
    report.

### T2 — `chat-pi`: chat unificata su Pi tramite l'estensione

- **Dipendenze**: T1.
- **Obiettivo**: interruttore Terminale | Chat sui tab Pi. La chat mostra:
  - messaggi in streaming (testo e ragionamento);
  - tool con risultati parziali e diff calcolato dagli argomenti di
    `edit`/`write`;
  - errori, retry, compaction e usage.

  Invio (`sendUserMessage`, con `deliverAs: "steer"` durante lo streaming) e
  interruzione (`ctx.abort()`) dalla chat.
- **Contesto**:
  - sezioni 1.3, 3 e 4.3 di questo documento;
  - `agents/pi_agent/extension.ts` ed `extension.rs`;
  - doc Pi in `node_modules/@earendil-works/pi-coding-agent/docs/`:
    `extensions.md` :613-1110 e :1651-1683, `json.md`.
- **Lavoro**:
  1. Modalità `cli-companion --chat-bridge <agente>`: processo ponte che
     autentica con `CLI_COMPANION_TOKEN`, inoltra all'IPC dell'app i frame JSONL
     ricevuti su stdin e scrive su stdout i comandi della chat per quel tab.
  2. Nell'estensione:
     - avvio unico del ponte, solo se `CLI_COMPANION_SESSION` è impostata;
     - inoltro degli eventi con limiti di dimensione;
     - esecuzione dei comandi;
     - lettura delle righe JSON separando solo su LF (la doc Pi avverte su
       U+2028/U+2029).
  3. Adapter Pi in `pi_agent/` (`decode_frame`, `ChatSession`) e
     `Some(self)` in `capabilities()`.
  4. Documentazione: sezione Pi della wiki.
- **Vincoli**:
  - nessun socket aperto da Node verso `127.0.0.1` (deve funzionare in WSL);
  - l'estensione resta inerte fuori da un tab cli-companion;
  - nessun cambio al lancio;
  - comportamento attuale delle notifiche invariato.
- **Fatto quando**: un tab Pi mostra la stessa sessione in Terminale e in Chat,
  con invio e interruzione dalla chat e messaggi visibili in entrambe le viste.
- **Verifica**:
  - comandi di verifica;
  - test Rust del ponte (token, limiti, frame malformati) e della mappatura su
    fixture di eventi Pi;
  - test di `extension.rs`: il `.ts` generato contiene l'avvio del ponte;
  - prova manuale descritta nel report.

### T3 — `chat-claude-specchio`: chat unificata su Claude Code (lettura e invio)

- **Dipendenze**: T1.
- **Obiettivo**: interruttore Terminale | Chat sui tab Claude Code. La chat
  mostra:
  - prompt utente;
  - tool call con input e output strutturati e diff da `structuredPatch`;
  - testo e ragionamento dell'assistente;
  - todo (`TaskCreated`/`TaskCompleted`/`TodoWrite`);
  - errori.

  Invio di messaggi (testo nel PTY) e interruzione (`Esc` nel PTY) dalla chat.
- **Contesto**:
  - sezioni 1.1, 3, 4.1 e 4.3 di questo documento;
  - `agents/claude_code/plugin.rs` (hook in forma exec);
  - `agents/claude_code/session_usage.rs` (lettura transcript e path WSL);
  - `automation/questions.rs:154-179` (scrittura nel PTY);
  - `agents/claude_code/input_profile.rs`;
  - doc hook <https://code.claude.com/docs/en/hooks>, doc sessioni (formato del
    transcript interno).
- **Lavoro**:
  1. Nuovi hook `UserPromptSubmit`, `PreToolUse`, `PostToolUse`,
     `PostToolUseFailure`, `TaskCreated`, `TaskCompleted` → frame `chat`.
     `Stop` porta anche `last_assistant_message`.
  2. Adapter con tail del transcript **tollerante**:
     - solo righe `user`/`assistant` note;
     - campi sconosciuti ignorati;
     - nessun errore se il formato cambia, solo degradazione al testo finale
       del turno.
  3. Invio:
     - testo normalizzato (via i caratteri di controllo e le sequenze ESC) in
       bracketed paste, poi Invio;
     - limite di lunghezza;
     - chat in sola lettura mentre il tab è in `needs-input`.
  4. Verificare il contenuto dell'hook `MessageDisplay`. Se porta il testo,
     usarlo al posto del transcript per il testo e documentarlo.
  5. Documentazione: sezione Claude Code della wiki.
- **Vincoli**:
  - nessuna dipendenza da `messaging_socket_path` o da altre interfacce non
    documentate;
  - gli hook esistenti mantengono il loro comportamento;
  - timeout degli hook di sola notifica invariato (10 s).
- **Fatto quando**:
  - una sessione interattiva mostra in Chat prompt, tool con diff, risposte e
    todo;
  - un messaggio scritto in chat arriva al TUI;
  - Interrompi ferma il turno;
  - con un transcript di formato sconosciuto la chat mostra comunque prompt,
    tool e testo finale.
- **Verifica**:
  - comandi di verifica;
  - test della mappatura su fixture di hook e di transcript (anche con righe
    sconosciute e malformate);
  - test della sanificazione del testo verso il PTY (ESC, controlli, unicode,
    lunghezza);
  - test di `plugin.rs` sugli hook generati;
  - prova manuale descritta nel report.

### T4 — `chat-claude-permessi`: card di permesso di Claude Code dalla chat

- **Dipendenze**: T3.
- **Obiettivo**: le richieste di permesso di Claude Code compaiono in Chat come
  card Consenti / Nega e la risposta arriva all'agente tramite l'hook
  `PermissionRequest`. In vista Terminale tutto resta come oggi.
- **Contesto**:
  - sezione 4.4 di questo documento;
  - `ipc/wire.rs:139-141` (`NotifyReply`), `ipc/client.rs:23`
    (`REPLY_TIMEOUT`), `ipc/gate.rs`, `plugin.rs:23` e :66;
  - doc "PermissionRequest decision control".
- **Lavoro**:
  1. `NotifyReply` con un campo neutro di decisione di permesso.
     `--notify permission-request` scrive su stdout il JSON
     `hookSpecificOutput` quando c'è una decisione.
  2. Timeout dedicato (hook e client), lungo solo per questo evento.
  3. Nell'hub: in vista Terminale, o con la chat chiusa, risposta immediata
     senza decisione. In vista Chat, card in attesa; al cambio vista o alla
     scadenza, rilascio senza decisione.
  4. Nega con `message`. Nessun `updatedPermissions` in questa prima versione.
  5. Aggiornare `ipc/gate.rs` perché `needs-input` e card non si duplichino.
- **Vincoli**:
  - `allow` solo da clic esplicito;
  - nessuna decisione automatica;
  - gli hook di sola notifica restano a 10 s.
- **Fatto quando**:
  - con un worker in `--permission-mode default`, la richiesta compare come
    card e Consenti/Nega sblocca o nega il tool;
  - in vista Terminale compare il dialogo del TUI senza attese.
- **Verifica**:
  - comandi di verifica;
  - test del client con risposta con e senza decisione e con timeout;
  - test dell'hub sul rilascio al cambio vista;
  - test di serializzazione del JSON di decisione;
  - prova manuale descritta nel report.

### T5 — `chat-worker`: chat per le sessioni dei worker automatici

- **Dipendenze**: T1, T2, T3.
- **Obiettivo**: anche i tab dei worker automatici hanno l'interruttore
  Terminale | Chat. I worker OpenCode girano sul server privato del tab e
  ricevono il prompt via API.
- **Contesto**:
  - sezione 5 (worker) di questo documento;
  - `agents/opencode/automation.rs`, `mode_rules.rs`;
  - `automation/host.rs:267-299`, `automation/questions.rs`.
- **Lavoro**:
  1. `Automation` di OpenCode via `ChatBridge::prepare_launch`, con regole di
     permesso in `OPENCODE_CONFIG_CONTENT` passate al server e prompt in
     `POST …/prompt`.
  2. Verifica che Claude Code e Pi non richiedano modifiche.
  3. Chat dei worker: le domande `ask_user` restano gestite da
     `automation/questions.rs`.
  4. Documentazione nella wiki.
- **Vincoli**:
  - nessun cambio al flusso di consegna dei worker (`get_task`/`complete_task`);
  - la continuazione Stop del plugin continua a funzionare, perché il plugin
    vive nel server (esperimento 7.1, punto 5).
- **Fatto quando**:
  - un task in coda eseguito da OpenCode, Claude Code o Pi mostra la chat;
  - i worker OpenCode completano con la stessa affidabilità di prima.
- **Verifica**:
  - comandi di verifica;
  - test di `opencode/automation.rs` aggiornati (regole nell'ambiente del
    server, prompt nel corpo HTTP e non su `argv`);
  - prova manuale con un task reale per agente.

### T6 — `chat-wsl`: chat unificata con gli agenti in WSL

- **Dipendenze**: T1, T2, T3.
- **Obiettivo**: la chat funziona anche quando l'agente gira in una distro
  WSL. Per OpenCode, se il server non è raggiungibile, la vista Chat è
  disabilitata con un messaggio chiaro.
- **Contesto**:
  - sezione 5 (WSL) di questo documento;
  - `pty/spawn.rs:67-90`, `pty/env.rs:53-64` (`WSLENV`);
  - `platform::wsl_to_windows_path`.
- **Lavoro**:
  1. Server OpenCode avviato nella distro e raggiunto via forwarding
     `localhost` (NAT) o rete mirrored. Raggiungibilità verificata con
     `/api/info` prima di mostrare la Chat.
  2. Verifica del ponte Pi e degli hook e transcript Claude in WSL.
  3. Documentazione dei limiti nella wiki.
- **Vincoli**: nessun bind su `0.0.0.0`; la password non passa sulla riga di
  comando di `wsl.exe` (usare `WSLENV`).
- **Fatto quando**: in una distro WSL con gli agenti installati la Chat
  funziona per i tre agenti, oppure è disabilitata con motivazione per
  OpenCode senza forwarding.
- **Verifica**:
  - comandi di verifica;
  - test unitari della costruzione del comando e dell'ambiente WSL;
  - prova manuale in WSL descritta nel report.

### T7 — `chat-review`: review finale della chat unificata

- **Dipendenze**: T1, T2, T3, T4, T5, T6.
- **Obiettivo**: revisione indipendente dell'intera funzionalità prima del
  rilascio.
- **Contesto**: questo documento; i diff dei task T1–T6.
- **Lavoro**:
  1. Verificare che il core non nomini agenti.
  2. Verificare la sicurezza:
     - password del server OpenCode mai esposta;
     - sanificazione del testo verso il PTY;
     - rendering senza HTML grezzo;
     - permessi solo da clic esplicito;
     - token sui frame `chat`.
  3. Verificare la robustezza ai cambi di formato (fixture con campi
     sconosciuti), le prestazioni (limiti di elementi e di dimensione,
     nessun re-render per ogni delta) e l'accessibilità dell'interruttore e
     delle card.
  4. Verificare che documentazione e wiki siano allineate.
  5. Correggere i difetti trovati o aprirli come follow-up.
- **Fatto quando**: tutti i comandi di verifica passano sul codice finale e
  le eventuali correzioni sono incluse.
- **Verifica**: tutti i comandi di verifica, più una prova manuale end-to-end
  dei tre agenti (Terminale ↔ Chat, invio, interruzione, permesso).
