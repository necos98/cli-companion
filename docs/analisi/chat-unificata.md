# Unified chat for coding agents (Terminal | Chat switch) — analysis and recommendation

> Analysis only: no changes to the app's code in this task.
> Environment verified on 2026-12-03 on Windows 11: Claude Code **2.1.335**,
> OpenCode **2.4.0** (`opencode-ai`, binary `opencode.exe`), Pi **1.6.0**
> (`@earendil-works/pi-coding-agent`). The experiments were done in
> `F:\Temp\claude\chatexp\` (outside the repo) and are described in section 7.
> npm package paths are under `C:\Users\jacob\AppData\Roaming\npm\node_modules\`.
> Visual concept: `docs/design/cli-companion-essenziale.html`.

## Summary

- **"Same session" in Terminal and in Chat can be had for all three agents**, but
  with three different mechanisms and different fidelity:
  - **OpenCode: full fidelity, "shared server" architecture** [tested].
    OpenCode 2.x's TUI is already an HTTP client of a server (`opencode serve`). If
    the app starts a private server per tab, the TUI in the PTY (`opencode --server
    <url> --session <id>`) and the chat (HTTP API + SSE) are two clients of the same
    server and the same session. The experiment showed streaming text, reasoning,
    tools, `permission.asked`, and the permission reply via HTTP. A second client
    (`opencode run --server … -s <id>`) wrote into the same session.
  - **Pi: high fidelity, "mirror from the extension" architecture** [documented].
    Our extension runs *inside* the TUI's process and receives the same events as RPC
    mode: `message_update` with deltas, `tool_execution_*`, `agent_settled`. It can
    also inject messages (`pi.sendUserMessage`) and interrupt (`ctx.abort()`). Pi
    doesn't let a second client connect to an already-started TUI. RPC mode (`--mode
    rpc`) is a process *without* a TUI, so it doesn't serve the "same session".
  - **Claude Code: good but not full fidelity, "mirror from hooks + transcript"
    architecture** [documented + tested]. No public interface lets a structured client
    connect to a local interactive session. `stream-json` exists only with `-p`, and
    two processes on the same session lose messages. The chat is reconstructed like
    this:
    - the **hooks** (public contract: prompt, tools with structured input/output and
      patch, end of turn with final text, permissions);
    - **reading the JSONL transcript**, for the intermediate text and the reasoning.
      Its format is declared *internal and unstable*, so a tolerant reader is needed.

    There's no per-token streaming. Permissions become Allow/Deny cards thanks to the
    `PermissionRequest` hook, which can return a decision.
- **Recommendation**:
  1. a **common message model** (`ChatItem`/`ChatEvent`) and a **new neutral
     `ChatBridge` contract** among the agent contracts, with a chat session per tab
     managed by the core and sent to the frontend on a Tauri `Channel` per tab (like
     the PTY);
  2. **OpenCode first** (full fidelity, the switch arrives immediately);
  3. **then Pi**, with a persistent channel from the extension to the app through a
     bridge process `cli-companion --chat-bridge`;
  4. **then Claude Code** in two steps: first reading and sending messages, then the
     permission cards with the blocking hook;
  5. finally the **automatic workers'** sessions and **WSL**.
- **Overall estimate**: 6 implementation tasks plus the review, about 15–22
  developer-days. The biggest risk is the instability of the formats: OpenCode's HTTP
  API declares itself "Experimental" (v0.0.1) and Claude Code's transcript is
  "internal".

---

## 1. Each agent's structured channels

### 1.1 Claude Code 2.1.335

| Channel | What it exposes | Stability | Evidence |
| --- | --- | --- | --- |
| **Hooks** (plugin `agents/claude_code/plugin.rs`) | 34 events, including `UserPromptSubmit` (prompt), `PreToolUse`/`PostToolUse` (`tool_name`, `tool_input`, `tool_use_id`, structured `tool_response`: for `Edit`/`Write` it contains `structuredPatch`, for Bash `stdout`/`stderr` and `bashEditDiff`), `PermissionRequest` (with a **decision** `allow`/`deny`, `updatedInput`, `message`, `interrupt`), `Notification` (`permission_prompt`, `idle_prompt`, `elicitation_dialog`), `Stop` (with `last_assistant_message`), `SessionStart`/`SessionEnd`, `TaskCreated`/`TaskCompleted`, `MessageDisplay` | Documented public contract | <https://code.claude.com/docs/en/hooks> ("PermissionRequest decision control", "PostToolUse input" sections, event table). Default timeout of a `command` hook: 600 s. Our plugin uses 10 s today (`plugin.rs:23`) |
| **JSONL transcript** (`transcript_path` in the hooks, `~/.claude/projects/<project>/<id>.jsonl`) | `user`/`assistant` messages with `text`, `thinking`, `tool_use`, `tool_result` blocks, plus structured `toolUseResult`. Written one block per line (`apiBlockIndex`) and **not per token** | **Internal**: "The entry format is internal to Claude Code and changes between versions" | <https://code.claude.com/docs/en/sessions#where-transcripts-are-stored>. Experiment 7.3: in 40 local transcripts there are ~14 line types, many internal (`api-request`, `atis-latch`, `session-owner`…). The hooks doc warns that the file "may lag the in-memory conversation" |
| **`-p --output-format stream-json`** (+ `--input-format stream-json`, `--include-partial-messages`, `--replay-user-messages`, `--include-hook-events`) | Full stream: `system/init` (with `capabilities`), `stream_event` (token deltas), `assistant`, `user`, `result`, `system/api_retry`, `permission_denied`. Permissions go through a host (`--permission-prompt-tool` or the Agent SDK's `canUseTool`) | Public (Agent SDK). Works **only with `-p`**, i.e. without a TUI | <https://code.claude.com/docs/en/headless>, experiment 7.3 |
| **`--resume <id>`** | Resumes a session from another process | Public. "If you resume the same session in two terminals or two `claude -p` runs at the same time, both write to one transcript. … messages from one of them can be missing" | <https://code.claude.com/docs/en/sessions#branch-a-session> |
| **Background sessions** (`--bg`, `claude attach`, `claude agents --json`, `claude logs`) | A session runs without a terminal and a TUI attaches to it; `logs` gives only the text output | Public, but TUI only (no structured stream to third parties) | `claude attach --help`, `claude agents --help` |
| **`messaging_socket_path`** in `system/init` | A named pipe per session (`\\.\pipe\LOCAL\cc-msg-…`) | **Undocumented**: don't use it | Experiment 7.3 |
| **Agent SDK** (TS/Python) | Same engine as `-p`, `canUseTool` callback, interrupt | Public | <https://code.claude.com/docs/en/agent-sdk/overview> |

**Conclusion for Claude Code.** The complete structured flow exists only for a process
*without a TUI*. An interactive session exposes to the outside the hooks (public, but
at tool and turn granularity) and the transcript (complete, but with an internal
format).

### 1.2 OpenCode 2.4.0

| Channel | What it exposes | Stability | Evidence |
| --- | --- | --- | --- |
| **`opencode serve`** (v2 HTTP API + SSE) | 160+ OpenAPI routes (`/openapi.json`). Among them: `POST /api/session`, `POST /api/session/{id}/prompt`, `GET /api/session/{id}/message`, `POST /api/session/{id}/interrupt`, `POST /api/session/{id}/command`, `GET/POST /api/session/{id}/permission[/{req}/reply]` (`once`/`always`/`reject`), `/api/session/{id}/form` (questions), `/api/session/{id}/diff`, `GET /api/event` (SSE). The events cover `session.text.delta`, `session.reasoning.delta`, `session.tool.called/progress/success/failed`, `permission.asked/replied`, `form.created`, `session.execution.started/succeeded/failed/interrupted`, `session.usage.updated`, `session.compaction.*` | `info.description`: **"Experimental HttpApi surface"**, `version: 0.0.1` | Experiment 7.1 |
| **Server authentication** | HTTP Basic `opencode:<password>`. The password is generated and printed, or taken from `OPENCODE_SERVER_PASSWORD` | Observed behaviour, not documented in the help | Experiment 7.1: `Bearer` → 401, Basic → 200, with the variable the password isn't printed |
| **TUI as a client** | `opencode --server <url>` ("Connect to a server URL instead of the background service"), `--session/-s <id>`. Without flags the TUI uses the shared per-user service; with `--standalone` it starts a private server `serve --stdio` as a child | Public (help) | `opencode --help`; `docs/wiki/integrare-un-coding-agent.md:971-987` |
| **TS plugin** (`agents/opencode/plugin.ts`) | SDK events (`session.created`, `permission.asked`, …) in the **server** process | Public | wiki :932+ |
| **ACP** (`opencode acp`) | Agent Client Protocol on stdio | Public | `opencode acp --help`. It's a separate process: it isn't the TUI's session |
| **`opencode run --format json`**, `opencode session export` | JSONL for a run and JSON of a session | Public | Experiment 7.1 |

**Conclusion for OpenCode.** The server *is* the session; the TUI and the API are equal
clients. It's the ideal case.

### 1.3 Pi 1.6.0

| Channel | What it exposes | Stability | Evidence |
| --- | --- | --- | --- |
| **RPC mode** (`pi --mode rpc`) | JSONL on stdin/stdout. Commands: `prompt`, `steer`, `follow_up`, `abort`, `get_messages`, `get_state`, `get_commands`, `bash`, `compact`, `switch_session`, `fork`… Events: `message_start/update/end` (`text_delta`, `thinking_delta`, `toolcall_*` deltas), `tool_execution_start/update/end`, `agent_settled`, `queue_update`, `compaction_*`. Extension UI via `extension_ui_request/response` (`select`, `confirm`, `input`, `editor`) | Documented (`docs/rpc.md`, `rpc-commands.md`, `json.md`, `rpc-extension-ui.md`) | Experiment 7.2 (`get_state`, `get_commands` answered) |
| **JSON mode** (`--mode json -p`) | Same event stream, output only | Documented (`docs/json.md`) | — |
| **Extensions API** (`agents/pi_agent/extension.ts`) | `pi.on(...)` on all the events above (`message_update`, `tool_execution_*`, `agent_*`, `input`), **blocking** `tool_call` (`{ block: true, reason }`), `pi.sendUserMessage(content, { deliverAs: "steer" \| "followUp" })` also with images, `ctx.abort()`, `ctx.isIdle()`, `ctx.sessionManager`, `ctx.ui.confirm/select` | Documented (`docs/extensions.md` :613-1110, :1567-1700) | — |
| **JSONL sessions** | Documented format (`docs/session-format.md`), versioned | Documented | Already read for tokens (`pi_agent/session_usage.rs`) |
| **SDK** (`docs/sdk.md`) | In-process Node | Documented | — |

**Conclusion for Pi.** Pi documents a complete structured stream, both in RPC and inside
the extension. But RPC and the TUI are **exclusive modes of the same process**:
`rpc-extension-ui.md` lists the TUI APIs that become no-ops in RPC. To have the same
session, therefore, one must go through the extension loaded in the TUI.

---

## 2. Architectures for "the same session" in Terminal and in Chat

### (a) Mirror

The TUI runs in the PTY as today. The chat is reconstructed from events or transcript,
and the chat's input reaches the PTY or an agent channel.

### (b) Server or headless

The agent runs in structured mode. The Terminal view is a TUI client of the same
session.

### (c) Hybrid or handoff

A TUI process and a headless process alternate on the same session with `--resume`, one
at a time.

### Comparison per agent

| | Claude Code | OpenCode | Pi |
| --- | --- | --- | --- |
| **(a) Mirror** | **Chosen.** Events from hooks (public) + text and reasoning from the transcript (internal). Input: text in the PTY with the existing input profile. Permissions: blocking `PermissionRequest` hook. Granularity: block and turn, no tokens | Possible (plugin in the server), but useless given (b) | **Chosen.** The extension forwards the events and receives the commands. Fidelity equal to RPC, tokens included |
| **(b) Server / headless** | **Not achievable**: no TUI attaches to a `-p` process. `claude attach` only applies to `--bg` sessions, which are TUIs without a structured stream to third parties | **Chosen.** Private `opencode serve` per tab + TUI `--server` in the PTY + chat over HTTP/SSE | Not achievable: RPC has no TUI |
| **(c) Handoff** | Possible only with the session stopped (close the TUI and start `claude -p --resume <id> --input-format stream-json`). Changing view restarts the process and loses "for this session" permissions, background jobs, and Monitors. Discarded as primary | Superfluous | Possible with `--session <id>` (TUI ↔ RPC), same defects. Discarded |

### Cross-cutting behaviours, for the chosen architecture

| Aspect | OpenCode (b) | Pi (a, extension) | Claude Code (a, hook + transcript) |
| --- | --- | --- | --- |
| Chat fidelity | Full: text and reasoning deltas, tools with state, diff (`/diff`), permissions, forms, usage | High: deltas, tools with partial results, steer/follow-up queue, compaction | Medium: prompt, tools (input/output, structured patch), turn's final text, reasoning and intermediate text from the transcript (lagging, best effort). No tokens |
| Latency | Local SSE (ms) | Local pipe (ms) | Hook: `--notify` process per event (~tens of ms). Transcript: depends on the asynchronous write (typically < 1 s) |
| Writing on one side | Both clients see everything: the TUI shows the chat's messages and vice versa | The TUI shows messages injected with `sendUserMessage` as user messages. The chat sees input typed in the TUI (`input`/`message_start` event) | The chat types into the PTY: it appears in the TUI as if written by hand. While the agent works it must be queued (Claude Code accepts queued input) |
| Permissions | `permission.asked` → card → `POST …/permission/{id}/reply` [tested]. Any connected client can reply (experiment 7.1, point 4). The card closes on `permission.replied` | Pi asks no permissions (`pi_agent/mod.rs:13`). Extensions' questions (`ctx.ui.confirm`) stay in the TUI; the chat shows an "answer in the terminal" card | `PermissionRequest`: the hook awaits the app's decision. If the active view is Terminal, the app answers "no decision" immediately and the TUI's dialog appears. See 4.4 |
| Interrupt | `POST /api/session/{id}/interrupt` | `ctx.abort()` from the extension | `Esc` written into the PTY (what the key does in the TUI) |
| Slash command | `GET /api/command` + `POST …/command` | `get_commands` / `sendUserMessage(..., { expandPromptTemplates: true })` | `/command` text in the PTY. The list comes from `system/init` of a probe or from the skills known to the app |
| Images | `files` in `prompt` | `sendUserMessage([{type:"image",…}])` | Only as a file path in the text (the TUI pastes images only from the clipboard) |

---

## 3. Common message model

Proposal for a neutral model, in Rust with `ts-rs` like the other DTOs (`src/bindings/`).
The chat is an **ordered list of `ChatItem`s** updated by **incremental `ChatEvent`s**.
That way each adapter can emit either the full picture (on open or reconnect) or the
deltas.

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
  | Notice           { level: Info|Warn|Error, text }   // retry, compaction, provider errors
  | TurnEnd          { outcome: Ok|Interrupted|Failed, usage: Usage? }

ChatEvent = Snapshot([ChatItem]) | Upsert(ChatItem) | AppendText { id, delta } | Remove { id }
ChatCommand = Send { text, images } | ReplyPermission { id, decision } | Answer { id, value }
            | Interrupt | RunCommand { name, args }
```

### Mapping and losses

| Element | Claude Code (hook + transcript) | OpenCode (v2 API) | Pi (extension) |
| --- | --- | --- | --- |
| User message | `UserPromptSubmit.prompt` | `Session.Message.User` / `session.inbox.*` event | `message_start` role `user` |
| Assistant text (streaming) | `assistant`/`text` line of the transcript, whole block; `Stop.last_assistant_message` as guarantee. **No deltas** | `session.text.delta` / `.ended` | `message_update.text_delta` / `text_end` |
| Reasoning | `thinking` block of the transcript (may be empty or summarised) | `session.reasoning.*` | `thinking_delta` / `thinking_end` |
| Tool call input/output | `PreToolUse`/`PostToolUse` (`tool_input`, `tool_response`) | `session.tool.called/progress/success/failed` | `tool_execution_start/update/end` |
| Diff | `tool_response.structuredPatch` (Edit/Write), `bashEditDiff` (Bash, beta) | `GET /api/session/{id}/diff` + tool content | `edit`/`write` arguments (`oldText`/`newText`) → diff computed by the adapter |
| Permission | `PermissionRequest` (tool, input, `permission_suggestions`) | `permission.asked` (`action`, `resources`, `save`) | — (Pi has no permissions) |
| Question | `AskUserQuestion` via `PermissionRequest` with `updatedInput` (doc: "AskUserQuestion … need this field") or TUI only | `form.created` + `form/{id}/reply` | Extension `ctx.ui.*`: TUI only |
| Todo | `TaskCreated`/`TaskCompleted` or the `TodoWrite` tool in `PostToolUse` | `todowrite` tool (tool event) | No native todo (only if an extension provides it) |
| Error | `StopFailure`, `PostToolUseFailure`, `Notification` | `session.execution.failed`, `session.retry.scheduled`, `session.tool.failed` | `message_update.error`, `compaction_*`, retry |
| Usage | Existing `SessionUsageReader` (transcript) | `session.usage.updated` | `message_update.usage` |

**What's lost.**
- **Claude Code:** per-token streaming; intermediate text when the transcript format
  changes (the turn's final text remains); the `AskUserQuestion` questions until part
  4.4 exists; pasted images.
- **OpenCode:** almost nothing. The experimental functions (voice, artifacts) remain
  out.
- **Pi:** the extensions' dialogs (`confirm`/`select`), which stay in the TUI, and the
  todos.

---

## 4. How to fit it into the contracts without making the core name an agent

### 4.1 The `ChatBridge` contract

Follow the pattern of the existing contracts (`agents/contracts/capabilities.rs:14-96`,
pattern of `SessionUsageReader` in `contracts/session_usage.rs:33-37`):

1. trait in `agents/contracts/chat_bridge.rs`;
2. field `chat_bridge: Option<&dyn ChatBridge>` in `Capabilities` and variant
   `Capability::ChatBridge` (`"chat-bridge"`). Also update `declared()`, which because
   of the exhaustive destructuring doesn't compile until updated;
3. a line in `conformance.rs`;
4. `Some(self)` in the integrations that implement it.

```rust
/// How an agent makes its session visible as a chat.
pub trait ChatBridge: Sync {
    /// Interactive launch tweak: command, variables, and support processes
    /// (e.g. OpenCode's private server). `None` = launch unchanged.
    fn prepare_launch(&self, ctx: &ChatLaunchContext) -> Result<Option<ChatLaunch>, String>;

    /// Opens a tab's chat source; the events go to `sink`.
    fn open(&self, ctx: ChatContext, sink: ChatSink) -> Result<Box<dyn ChatSession>, String>;

    /// Translates a raw frame that arrived at the app's IPC (hook or extension)
    /// into chat events. The core doesn't know its format.
    fn decode_frame(&self, frame: &serde_json::Value) -> Vec<ChatEvent>;
}

pub trait ChatSession: Send {
    fn snapshot(&self) -> Result<Vec<ChatItem>, String>;
    fn send(&self, cmd: ChatCommand) -> Result<(), String>;
    fn close(&self);
}
```

The core sees only `ChatItem`, `ChatEvent`, and `ChatCommand`. HTTP, files, and the PTY
stay inside the integrations' folders. The rules of `agents/architecture.rs` and
`tests/architecture.test.mjs:174` remain respected.

To write into the PTY (Claude Code), the adapter receives from the core a neutral
`PtyWriter` capability (tab → `pty_write`), the same one used by
`automation/questions.rs:154-179`. That way the core doesn't know *what* is written.

### 4.2 Event flow

```text
 OpenCode:   opencode serve (private) ──SSE/HTTP──► opencode adapter ─┐
 Pi:         extension ──stdin/stdout──► cli-companion --chat-bridge ─TCP/IPC─► pi adapter ─┤
 Claude:     hook ──cli-companion --notify (chat frame)──► IPC ─► claude adapter ─┤ + transcript tail
                                                                       ▼
                         chat/hub.rs (per tab: ChatItem state, dedupe, limits)
                                                                       ▼
                     Channel<ChatEvent> per tab (like PtyEvent, pty/mod.rs:31-37)
                                                                       ▼
            src/app/chatKeeper.ts (like ptyKeeper) ─► ChatView ◄─ switch in PaneHeader.tsx
                                                                       │
            commands: invoke("chat_send"/"chat_reply_permission"/"chat_interrupt") ─► ChatSession::send
```

- **IPC**: the server (`ipc/server.rs`, TCP on `127.0.0.1`, token `CLI_COMPANION_TOKEN`)
  today receives the `--notify` payloads. A `chat` frame type is added, which the core
  passes to `decode_frame` of the integration indicated in the payload (`agent`, as
  `NotifyPayload` already does).
- **Hook replies**: `NotifyReply` (`ipc/wire.rs:139-141`) today carries only `block`. It
  must be extended with a neutral field `permission: Option<PermissionDecision>`. A
  long reply timeout is also needed for that event: today `REPLY_TIMEOUT` is 4 s
  (`ipc/client.rs:23`) and the hook timeout is 10 s (`plugin.rs:23`).
- **Frontend**:
  - a `ChatView` component mounted next to the terminal in `TerminalView.tsx`. The
    hidden panel stays mounted, as today (`TerminalGrid.tsx:51-52`);
  - a two-state switch in `PaneHeader.tsx`, visible only if the `chat-bridge` capability
    is declared;
  - per-tab state in a `chatKeeper`, which keeps the list and reattaches on remounting
    like `src/lib/ptyKeeper.ts`.

  There's no i18n in the project: the texts go in Italian, like the rest of the UI.

### 4.3 Launch specifics (inside the integrations)

- **OpenCode** (`prepare_launch`):
  1. starts `opencode serve --hostname 127.0.0.1 --port <free>` with the tab's environment
     (`CLI_COMPANION_*` variables, model in `OPENCODE_CONFIG_CONTENT`) and a random
     `OPENCODE_SERVER_PASSWORD`;
  2. creates the session via API;
  3. the PTY command becomes `opencode --server <url> --session <id>`, with the password
     passed in the environment and never on the command line.

  The plugin stays active because the server inherits `CLI_COMPANION_SESSION` and has no
  `--service` in `argv`, the condition of `plugin.ts`. Experiment 7.1 confirms it: the
  plugin injected the Stop continuation. `--standalone` is no longer needed, because
  the app starts the private server. Resume (`opencode/resume.rs`) moves to `--server …
  --session <id>` on the tab's server.
- **Pi**: the launch doesn't change. The extension, if `CLI_COMPANION_SESSION` is set,
  starts **once** the child `cli-companion --chat-bridge pi` and writes the events to it
  in JSONL on stdin; from stdout it reads the chat's commands (`send`/`interrupt`). A
  bridge process is used instead of a socket opened by Node toward `127.0.0.1` because
  in WSL (NAT network) the distro's loopback isn't Windows'. The Windows exe started by
  interop instead reaches the app as the `--notify` hooks already do.
- **Claude Code**: the launch doesn't change. The plugin adds the `UserPromptSubmit`,
  `PreToolUse`, `PostToolUse`, and `PostToolUseFailure` hooks with `--notify chat …`,
  in exec form like the existing ones (`plugin.rs:50-70`). The adapter tails the
  transcript from `transcript_path`, resolved for WSL by `resolve_transcript_path`
  (`claude_code/session_usage.rs:195-202`).

### 4.4 Claude Code permissions from the chat

The `PermissionRequest` hook already exists (`plugin.rs:66`) and today doesn't decide.
New behaviour:

1. `--notify permission-request` awaits the app's answer (hook timeout raised, e.g.
   300 s);
2. if the tab is in **Terminal** view, or the chat isn't open, the app answers
   immediately without a decision and the TUI shows its dialog, as today;
3. if the tab is in **Chat** view, the app shows the card:
   - Allow → `{"hookSpecificOutput":{"hookEventName":"PermissionRequest","decision":{"behavior":"allow"}}}`;
   - Deny → `behavior: "deny"` with `message`;
   - if the user returns to Terminal, or the time expires, the app releases the hook
     without a decision and the dialog appears in the TUI.

Note: Claude Code's interactive tabs start with `--dangerously-skip-permissions`
(`claude_code/mod.rs:33`). There the permission cards rarely appear. They serve
especially the workers with `--permission-mode` (`claude_code/automation.rs:12-49`).

---

## 5. Environment constraints

- **Windows**:
  - everything proposed works on Windows: experiments 7.1–7.3 on Windows 11;
  - the OpenCode server is a child process of the app, it must be terminated on tab
    close, with a job object or process-tree kill like for the PTY;
  - ports must be chosen free and bound to `127.0.0.1`.
- **WSL**:
  - **Claude Code**: hooks and transcript are already handled in WSL (interop +
    `\\wsl.localhost\…` path).
  - **Pi**: the bridge process `cli-companion --chat-bridge` is a Windows exe started by
    interop, like `--notify` today.
  - **OpenCode**: the server runs in the distro. The app must reach it:
    - with WSL2's `localhost` port forwarding (active by default in NAT mode; **to
      verify** with a bind on `127.0.0.1` of the distro);
    - or with "mirrored" networking.

    Otherwise only the Terminal view remains (declared degradation). It goes in a
    separate task (T6).
- **Automatic workers**: the workers also run in PTY tabs (`automation/host.rs:298-299`,
  the command is written into the tab). The chat therefore opens the same way:
  - for **Claude Code** and **Pi** nothing changes in the launch;
  - for **OpenCode** `automation.rs` must also go through the tab's private server (today
    `opencode --standalone --prompt …`), with the prompt sent via `POST …/prompt`
    instead of on the command line. This also eliminates the prompt's quoting limits.

  The workers' chat is mostly read-only. The replies to the workers' questions continue
  to go through `automation/questions.rs`. The Claude workers' permission cards follow
  4.4.
- **Headroom proxy**:
  - no impact for Claude Code and Pi: same process, same variables
    (`headroom/launch.rs:80`, `claude_code/proxy_routing.rs`, `pi_agent/proxy_routing.rs`);
  - OpenCode today has no `ProxyRouting` (`opencode/mod.rs:106`). If it gets one, the
    variables must be given to the **server**, which makes the model calls, and not to
    the TUI.
- **OpenCode permissions with multiple clients**: in experiment 7.1 (point 4), the
  `opencode run` client printed `permission requested: cli-companion_get_task (*);
  auto-rejecting`. The permission rules therefore live in the server, and **any
  connected client can reply** to a request. With the TUI and the chat connected,
  whoever arrives first replies. The interactive TUI doesn't reply on its own (only
  `run` does), but the chat must close the card when `permission.replied` arrives from
  another client.
- **Security**:
  - **OpenCode server**: bind only `127.0.0.1`, random password (≥ 32 bytes) per tab in
    `OPENCODE_SERVER_PASSWORD`, never in `argv` nor in the logs, no `--cors`. The API
    exposes `fs/read`, `experimental.fs.write`, `pty.create`: whoever has the password
    has the agent's powers, so the password must never leave the Rust process (the
    frontend uses Tauri commands, it doesn't speak HTTP to the server).
  - **Text from the chat to the PTY** (Claude Code):
    - it must be normalised and wrapped in bracketed paste;
    - control characters and ESC sequences must be removed, otherwise pasted text could
      press keys in the TUI (e.g. confirm a dialog);
    - the length must be limited.
  - **Rendering**: text, tool output, and diffs are untrusted input, to be shown as text
    and markdown **without raw HTML** (XSS in the Tauri webview) and with links opened
    only through the opener plugin, upon confirmation.
  - **Permissions**: an `allow` decision starts only from an explicit user click, never
    by default. `always`/`updatedPermissions` must be shown as a separate, clear choice.
  - **IPC**: `chat` frames go through the same token check as `--notify` (`pty/env.rs:53-64`).
    Sizes must be limited (like `STDOUT_MAX`/`TEXT_MAX` in `extension.ts`) and so must
    the number of `ChatItem`s per tab, with pagination toward the older history.

---

## 6. Risks, unknowns, and estimate

| Risk | Impact | Mitigation |
| --- | --- | --- |
| OpenCode's "Experimental" v0.0.1 HTTP API: routes and events may change | High | Isolated, tolerant adapter (unknown fields ignored), major version checked by `opencode/version.rs`, tests on recorded SSE fixtures, degradation to Terminal view only if `/api/info` doesn't answer as expected |
| Claude Code's transcript format declared internal | Medium | Use the transcript only to enrich (intermediate text, reasoning). The load-bearing structure comes from the public hooks. Per-version fixtures and fallback to `Stop.last_assistant_message` |
| Blocking `PermissionRequest` hook: timeouts and races between TUI and chat | Medium | Immediate release in Terminal view, explicit timeout, tests on the gate (`ipc/gate.rs`) |
| Claude's event order (concurrent hooks + lagging transcript) | Medium | `tool_use_id`/`uuid` key and idempotent upserts in the hub |
| OpenCode's TUI with `--server` + password in env: tested only with `opencode run`, not with the interactive TUI | Medium | **Phase 0 of T1**: manual test in the app's PTY before writing the adapter |
| WSL + OpenCode server (port reachability) | Medium | Separate task (T6), declared degradation |
| Resource usage: one OpenCode server per tab | Low | Started only for OpenCode tabs, closed with the tab |
| Chat input while Claude's TUI has a dialog open | Low | Read-only chat while a `needs-input` is open (state already known in `src/lib/agents.ts`) |

**Unknowns to close in the tasks:**
1. the exact behaviour of the OpenCode TUI connected to an external server (resume,
   close, non-existent `--session`);
2. the content of Claude Code's `MessageDisplay` hook, which the doc describes as "runs
   while assistant message text streams". If it carried the text, it would avoid the
   transcript. To verify in T3;
3. WSL forwarding.

**Estimate** (developer-days, tests and documentation included):

| Task | Days |
| --- | --- |
| T1 Foundations + OpenCode with switch | 5–7 |
| T2 Pi | 2–3 |
| T3 Claude Code reading and sending | 3–4 |
| T4 Claude Code permission cards | 1–2 |
| T5 Automatic workers | 2–3 |
| T6 WSL | 1–2 |
| T7 Review | 1 |
| **Total** | **15–22** |

---

## 7. Experiments

All in `F:\Temp\claude\chatexp\`, outside the repo. The `CLI_COMPANION_*` variables of
the work session were removed with `env -u` (except where indicated).

### 7.1 OpenCode 2.4.0: server, SSE, permissions, second client

1. `opencode serve --port 47811 --hostname 127.0.0.1` → `Server listening on
   http://127.0.0.1:47811` and `server password …` printed.
   - `/openapi.json` without credentials: 401.
   - With `Authorization: Bearer`: 401.
   - With Basic `opencode:<password>`: 200.

   OpenAPI: `info.description = "Experimental HttpApi surface for selected instance
   routes."`, `version 0.0.1`, 541 schemas.
2. `curl -N /api/event` (SSE) in the background, then `POST /api/session` (free model
   `opencode/big-pickle`) and `POST /api/session/{id}/prompt` with *"Create a file
   hello.txt…"*. Events received, in order:
   - `session.execution.started`, `session.step.*`, `session.reasoning.delta` (×6),
     `session.tool.input.started/ended`;
   - `session.tool.called` (`input: {path:"hello.txt", content:"ciao"}`),
     `session.tool.success`;
   - `session.text.delta`, `session.text.ended` (`"OK"`), `session.usage.updated`,
     `session.execution.succeeded`.

   The file was created.
3. Server restarted with
   `OPENCODE_CONFIG_CONTENT='{"permissions":[{"action":"*","resource":"*","effect":"ask"},{"action":"read","resource":"*","effect":"allow"}]}'`
   and `OPENCODE_SERVER_PASSWORD=exp-pass-123`.
   - The password is no longer printed and Basic with that password → 200.
   - Prompt: *"Use the bash tool to run: echo hi > perm.txt"*.
   - `permission.asked` event:
     `{"id":"per_…","action":"shell","resources":["echo hi > perm.txt"],"save":["echo *"],"source":{"type":"tool",…}}`.
     The request also appears in `GET /api/session/{id}/permission`.
   - `POST …/permission/{id}/reply {"decision":"once"}` → `permission.replied`,
     `session.tool.success`, `session.execution.succeeded`; `perm.txt` contains `hi`.
4. `OPENCODE_SERVER_PASSWORD=… opencode run --server http://127.0.0.1:47812 -s <id>
   --format json "Reply with just the word SECOND"` → answer `SECOND` in the **same
   session**. `GET /api/session/{id}/message` lists (from the most recent) the messages
   of both clients.
5. Useful side effect: in this step the `CLI_COMPANION_*` variables were inherited, and
   the **cli-companion plugin loaded by the server** injected its Stop continuation
   ("You ended your turn without calling complete_task…"). Proof that the plugin and
   rules live in the server, and that with the server started by the app with the tab's
   environment the notifications keep working.

**Known adapter limits** (final review):
- `GET /api/session/{id}/message` doesn't appear paginated: the response is read whole
  up to 64 MiB; beyond that the chat is unavailable and says so. A truncated or non-JSON
  response is an error (never an empty history) and the reconnection, after 8 failed
  attempts in a row, closes the chat with the reason.
- The `GET /api/event` stream has no inactivity timeout: the server isn't known to send
  keep-alive, so a timeout would break idle sessions. A server that dies closes the
  socket and the chat notices.
- On (re)connection, `GET /api/session/{id}/permission` is reread: requests opened before
  the connection return as cards.
- With `--continue`/`-c`/`--fork` in the launch line the tab starts without chat
  (rewriting them into `--session` would change their meaning).

**Not tested**: the interactive TUI `opencode --server <url>` (needs a real terminal).
The help documents it and it's the TUI's default behaviour toward the shared service
(wiki :971-981).

### 7.2 Pi 1.6.0: RPC mode

`printf '{"id":"1","type":"get_state"}\n{"id":"2","type":"get_commands"}\n' | pi --mode
rpc --no-session --offline` → two `response`s with `success: true`:
- state with model, `thinkingLevel`, `sessionId`, `isStreaming:false`;
- command list of the installed extensions (`websearch`, `curator`, …).

No call to the model. Streaming and tools are documented in `docs/json.md` and weren't
tested here so as not to consume provider credit.

### 7.3 Claude Code 2.1.335: stream-json and transcript

1. `claude -p "Reply with just: hi" --model haiku --output-format stream-json --verbose
   --include-partial-messages --permission-prompts none` → lines:
   - `system/hook_started`, `system/hook_response`;
   - `system/init` with `claude_code_version: 2.1.335`, `capabilities` (e.g.
     `interrupt_receipt_v1`, `msg_lifecycle_v1`), `messaging_socket_path`
     (`\\.\pipe\LOCAL\cc-msg-…`, undocumented), and `permissionMode`;
   - `stream_event` (`message_start`, `content_block_delta`, …), `assistant`,
     `rate_limit_event`, `result/success`.
2. Analysis of the 40 most recent transcripts in `~/.claude/projects`:
   - line types: `assistant`, `user`, `api-request`, `attachment`, `mode`,
     `permission-mode`, `session-owner`, `atis-latch`, `last-prompt`, `ai-title`,
     `api-request-blob`, `tools-used`, `file-history-snapshot`…;
   - `toolUseResult` of Edit with `structuredPatch`, `originalFile`,
     `oldString`/`newString`; of Bash with `stdout`/`stderr`/`interrupted`.

   One block per line (`apiBlockIndex`), no token deltas.

---

## 8. Recommendation and phased plan

1. **Phase 1, foundations + OpenCode (T1).**
   - Common model, `ChatBridge` contract, per-tab hub, `Channel` to the frontend,
     `ChatView` and switch in `PaneHeader`.
   - First OpenCode adapter with a private server per tab.
   - End of phase: working switch, messages, tools with diff, permission cards with
     Allow/Deny, interrupt.
2. **Phase 2, Pi (T2).** Persistent `--chat-bridge` channel, Pi adapter, streaming
   messages, tools, sending and interrupting from the chat.
3. **Phase 3, Claude Code (T3, T4).**
   - Mirror from hooks plus a tolerant transcript tail, sending via the PTY, interrupt
     with `Esc`.
   - Then permission cards with the blocking hook and release in Terminal view.
4. **Phase 4, workers and WSL (T5, T6).**
   - OpenCode automatic sessions on the private server, workers' chat.
   - Reachability of the OpenCode server in WSL, or explicit degradation.
5. **Final review (T7).**

Each task updates in the same commit `docs/wiki/integrare-un-coding-agent.md` (new
contract and per-agent sections) and `docs/DESIGN.MD`.

## Verified / deduced distinction

**Verified** (experiments 7.1–7.3 or repo code):
- OpenCode:
  - v2 HTTP API with Basic auth and `OPENCODE_SERVER_PASSWORD`;
  - SSE events of text, reasoning, tools, and permissions;
  - permission reply via HTTP;
  - second client on the same session;
  - cli-companion plugin active in the server.
- Pi: working RPC mode (`get_state`, `get_commands`).
- Claude Code: `stream-json` event types; structure of the local transcripts.
- Repo:
  - absence of an allow/deny reply channel (`ipc/wire.rs:139-141`);
  - interactive Claude tabs with `--dangerously-skip-permissions`.

**Documented but not tested here**:
- Claude Code: `PermissionRequest` hook decision; `PostToolUse` fields; warnings about
  the transcript and concurrent resume.
- Pi: extension events and API (`sendUserMessage`, `ctx.abort`, blocking `tool_call`);
  streaming in RPC.
- OpenCode: TUI `--server <url>`.

**Deduced**:
- the `ChatBridge` contract and the event flow;
- the feasibility of the `--chat-bridge` bridge in WSL (by analogy with `--notify`);
- the forwarding of the OpenCode server's port from WSL;
- the use of `Esc` and bracketed paste for Claude Code from the chat;
- the estimates.

---

## Proposed tasks

> The `propose_tasks` tool wasn't available in this session: the tasks must be queued by
> Intake. Project verification commands (`CONTRIBUTING.md:27-35`):
> - from `src-tauri/`: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`,
>   `env -u WSLENV cargo test`;
> - from the root: `npm run bindings` (no diff), `npm run lint`, `npm run format:check`,
>   `npm run typecheck`, `npm test`.
>
> Along with each task, pass this document (`docs/analisi/chat-unificata.md`).

### T1 — `chat-fondamenta-opencode`: Terminal | Chat switch and unified chat on OpenCode

- **Dependencies**: none.
- **Goal**: in the panel header of an OpenCode tab a **Terminal | Chat** switch appears
  that shows the same session as a TUI or as a chat. The chat shows:
  - user and assistant messages with streaming text and reasoning;
  - tool calls with input, state, output, and diff;
  - permissions as Allow once / Always allow / Deny cards;
  - errors and usage.

  From the chat you send messages and interrupt the agent.
- **Context**:
  - architecture (b) of section 2 and the contract of section 4 of this document;
  - existing contracts: `src-tauri/src/agents/contracts/capabilities.rs` (pattern
    `SessionUsageReader`);
  - PTY: `src-tauri/src/pty/mod.rs` (`Channel` per tab);
  - frontend: `src/components/PaneHeader.tsx`, `src/components/TerminalView.tsx`,
    `src/components/workbench/TerminalGrid.tsx`, `src/lib/ptyKeeper.ts`;
  - OpenCode: `agents/opencode/interactive_launch.rs`, `resume.rs`, `plugin.ts`, wiki
    :932+;
  - API verified in experiment 7.1: Basic auth `opencode:<password>`,
    `OPENCODE_SERVER_PASSWORD`, `/api/event` SSE, `/api/session/{id}/prompt`,
    `/message`, `/interrupt`, `/permission/{id}/reply`, `/diff`.
- **Work**:
  0. **Preliminary test**: in the app's PTY, `opencode --server <url> --session <id>`
     with the password in env connects and shows the session created via API. If it
     fails, stop and report the outcome.
  1. Common model `ChatItem`/`ChatEvent`/`ChatCommand` (Rust, `ts-rs`, `npm run bindings`)
     in a neutral core module (e.g. `src-tauri/src/chat/`).
  2. `ChatBridge` contract + `Capability::ChatBridge`, `declared()`, `conformance.rs`.
  3. Per-tab hub: state, idempotent upserts, size limits. Tauri commands `chat_open`,
     `chat_send`, `chat_reply_permission`, `chat_interrupt`, `chat_close` with
     `Channel<ChatEvent>`.
  4. OpenCode adapter:
     - private server per tab, started by the app with the tab's environment, bound to
       `127.0.0.1` on a free port, with a random password only in env;
     - TUI launch `--server … --session …` and consistent resume;
     - SSE client with reconnection;
     - event mapping → `ChatItem`;
     - server close with the tab;
     - check of the supported major version.
  5. Frontend:
     - accessible switch (group of two buttons with `aria-pressed`, reachable by
       keyboard, visible focus), shown only if the integration declares `chat-bridge`;
     - `ChatView` with loading, error, and empty states;
     - `chatKeeper`;
     - markdown rendering without raw HTML, diff as text;
     - texts in Italian (there's no i18n).
  6. Documentation: wiki (new contract, OpenCode section) and `docs/DESIGN.MD`.
- **Constraints**:
  - the core names no agents (`agents/architecture.rs`, `tests/architecture.test.mjs`);
  - the server's password must never be in `argv`, logs, or the frontend;
  - the frontend doesn't speak HTTP to the server;
  - the behaviour of Claude Code and Pi tabs stays unchanged (no switch);
  - OpenCode workers' launch stays unchanged (T5);
  - no new dependencies unless necessary: for HTTP/SSE use the ones already in
    `Cargo.toml`, or justify a maintained and widespread one.
- **Done when**:
  - a new or resumed OpenCode tab shows the switch;
  - in Chat the streaming messages and the tools with diff are visible;
  - a message sent from the chat also appears in the TUI, and vice versa;
  - a permission card replies and unblocks the agent;
  - Interrupt stops the turn;
  - closing the tab terminates the server.
- **Verification**:
  - all the verification commands above;
  - Rust tests of the adapter on recorded SSE fixtures (mapping, unknown events
    ignored, reconnection);
  - hub tests (upserts, limits);
  - `node --test` tests of the `chatKeeper` and the chat state logic;
  - `cargo test conformance`;
  - manual test in the app with a free `opencode/*` model, described in the report.

### T2 — `chat-pi`: unified chat on Pi through the extension

- **Dependencies**: T1.
- **Goal**: Terminal | Chat switch on Pi tabs. The chat shows:
  - streaming messages (text and reasoning);
  - tools with partial results and diff computed from the `edit`/`write` arguments;
  - errors, retries, compaction, and usage.

  Sending (`sendUserMessage`, with `deliverAs: "steer"` during streaming) and interrupting
  (`ctx.abort()`) from the chat.
- **Context**:
  - sections 1.3, 3, and 4.3 of this document;
  - `agents/pi_agent/extension.ts` and `extension.rs`;
  - Pi docs in `node_modules/@earendil-works/pi-coding-agent/docs/`: `extensions.md`
    :613-1110 and :1651-1683, `json.md`.
- **Work**:
  1. `cli-companion --chat-bridge <agent>` mode: a bridge process that authenticates with
     `CLI_COMPANION_TOKEN`, forwards to the app's IPC the JSONL frames received on stdin,
     and writes the chat's commands for that tab to stdout.
  2. In the extension:
     - single start of the bridge, only if `CLI_COMPANION_SESSION` is set;
     - event forwarding with size limits;
     - command execution;
     - reading the JSON lines splitting only on LF (the Pi doc warns about
       U+2028/U+2029).
  3. Pi adapter in `pi_agent/` (`decode_frame`, `ChatSession`) and `Some(self)` in
     `capabilities()`.
  4. Documentation: Pi section of the wiki.
- **Constraints**:
  - no socket opened by Node toward `127.0.0.1` (must work in WSL);
  - the extension stays inert outside a cli-companion tab;
  - no change to the launch;
  - current notifications behaviour unchanged.
- **Done when**: a Pi tab shows the same session in Terminal and in Chat, with sending
  and interrupting from the chat and messages visible in both views.
- **Verification**:
  - verification commands;
  - Rust tests of the bridge (token, limits, malformed frames) and of the mapping on Pi
    event fixtures;
  - `extension.rs` tests: the generated `.ts` contains the bridge start;
  - manual test described in the report.

### T3 — `chat-claude-specchio`: unified chat on Claude Code (reading and sending)

- **Dependencies**: T1.
- **Goal**: Terminal | Chat switch on Claude Code tabs. The chat shows:
  - user prompt;
  - tool calls with structured input and output and diff from `structuredPatch`;
  - assistant text and reasoning;
  - todo (`TaskCreated`/`TaskCompleted`/`TodoWrite`);
  - errors.

  Sending messages (text in the PTY) and interrupting (`Esc` in the PTY) from the chat.
- **Context**:
  - sections 1.1, 3, 4.1, and 4.3 of this document;
  - `agents/claude_code/plugin.rs` (exec-form hooks);
  - `agents/claude_code/session_usage.rs` (transcript reading and WSL paths);
  - `automation/questions.rs:154-179` (writing into the PTY);
  - `agents/claude_code/input_profile.rs`;
  - hooks doc <https://code.claude.com/docs/en/hooks>, sessions doc (internal transcript
    format).
- **Work**:
  1. New hooks `UserPromptSubmit`, `PreToolUse`, `PostToolUse`, `PostToolUseFailure`,
     `TaskCreated`, `TaskCompleted` → `chat` frame. `Stop` also carries
     `last_assistant_message`.
  2. Adapter with a **tolerant** transcript tail:
     - only known `user`/`assistant` lines;
     - unknown fields ignored;
     - no error if the format changes, only degradation to the turn's final text.
  3. Sending:
     - normalised text (control characters and ESC sequences removed) in bracketed
       paste, then Enter;
     - length limit;
     - read-only chat while the tab is in `needs-input`.
  4. Verify the content of the `MessageDisplay` hook. If it carries the text, use it
     instead of the transcript for the text and document it.
  5. Documentation: Claude Code section of the wiki.
- **Constraints**:
  - no dependency on `messaging_socket_path` or other undocumented interfaces;
  - the existing hooks keep their behaviour;
  - notification-only hook timeout unchanged (10 s).
- **Done when**:
  - an interactive session shows in Chat the prompt, tools with diff, answers, and todo;
  - a message written in chat reaches the TUI;
  - Interrupt stops the turn;
  - with a transcript of an unknown format the chat still shows prompt, tools, and final
    text.
- **Verification**:
  - verification commands;
  - mapping tests on hook and transcript fixtures (also with unknown and malformed
    lines);
  - tests of the text sanitisation toward the PTY (ESC, control characters, unicode,
    length);
  - `plugin.rs` tests on the generated hooks;
  - manual test described in the report.

### T4 — `chat-claude-permessi`: Claude Code permission cards from the chat

- **Dependencies**: T3.
- **Goal**: Claude Code's permission requests appear in Chat as Allow / Deny cards and
  the reply reaches the agent through the `PermissionRequest` hook. In Terminal view
  everything stays as today.
- **Context**:
  - section 4.4 of this document;
  - `ipc/wire.rs:139-141` (`NotifyReply`), `ipc/client.rs:23` (`REPLY_TIMEOUT`),
    `ipc/gate.rs`, `plugin.rs:23` and :66;
  - doc "PermissionRequest decision control".
- **Work**:
  1. `NotifyReply` with a neutral permission decision field. `--notify permission-request`
     writes the `hookSpecificOutput` JSON to stdout when there's a decision.
  2. Dedicated timeout (hook and client), long only for this event.
  3. In the hub: in Terminal view, or with the chat closed, immediate reply without a
     decision. In Chat view, a pending card; on view change or expiry, release without a
     decision.
  4. Deny with `message`. No `updatedPermissions` in this first version.
  5. Update `ipc/gate.rs` so `needs-input` and cards don't duplicate.
- **Constraints**:
  - `allow` only from an explicit click;
  - no automatic decision;
  - notification-only hooks stay at 10 s.
- **Done when**:
  - with a worker in `--permission-mode default`, the request appears as a card and
    Allow/Deny unblocks or denies the tool;
  - in Terminal view the TUI's dialog appears without waiting.
- **Verification**:
  - verification commands;
  - client tests with a reply with and without a decision and with a timeout;
  - hub tests on release at view change;
  - serialization tests of the decision JSON;
  - manual test described in the report.

### T5 — `chat-worker`: chat for the automatic workers' sessions

- **Dependencies**: T1, T2, T3.
- **Goal**: the automatic workers' tabs also have the Terminal | Chat switch. OpenCode
  workers run on the tab's private server and receive the prompt via API.
- **Context**:
  - section 5 (workers) of this document;
  - `agents/opencode/automation.rs`, `mode_rules.rs`;
  - `automation/host.rs:267-299`, `automation/questions.rs`.
- **Work**:
  1. OpenCode's `Automation` via `ChatBridge::prepare_launch`, with permission rules in
     `OPENCODE_CONFIG_CONTENT` passed to the server and the prompt in `POST …/prompt`.
  2. Verify that Claude Code and Pi require no changes.
  3. Workers' chat: the `ask_user` questions stay handled by `automation/questions.rs`.
  4. Documentation in the wiki.
- **Constraints**:
  - no change to the workers' delivery flow (`get_task`/`complete_task`);
  - the plugin's Stop continuation keeps working, because the plugin lives in the server
    (experiment 7.1, point 5).
- **Done when**:
  - a queued task run by OpenCode, Claude Code, or Pi shows the chat;
  - the OpenCode workers complete with the same reliability as before.
- **Verification**:
  - verification commands;
  - updated `opencode/automation.rs` tests (rules in the server's environment, prompt in
    the HTTP body and not on `argv`);
  - manual test with a real task per agent.

### T6 — `chat-wsl`: unified chat with the agents in WSL

- **Dependencies**: T1, T2, T3.
- **Goal**: the chat also works when the agent runs in a WSL distro. For OpenCode, if
  the server isn't reachable, the Chat view is disabled with a clear message.
- **Context**:
  - section 5 (WSL) of this document;
  - `pty/spawn.rs:67-90`, `pty/env.rs:53-64` (`WSLENV`);
  - `platform::wsl_to_windows_path`.
- **Work**:
  1. OpenCode server started in the distro and reached via `localhost` forwarding (NAT)
     or mirrored networking. Reachability verified with `/api/info` before showing the
     Chat.
  2. Verification of the Pi bridge and of the Claude hooks and transcript in WSL.
  3. Documentation of the limits in the wiki.
- **Constraints**: no bind on `0.0.0.0`; the password doesn't pass on the `wsl.exe`
  command line (use `WSLENV`).
- **Done when**: in a WSL distro with the agents installed the Chat works for the three
  agents, or is disabled with a reason for OpenCode without forwarding.
- **Verification**:
  - verification commands;
  - unit tests of the command and WSL environment construction;
  - manual test in WSL described in the report.

### T7 — `chat-review`: final review of the unified chat

- **Dependencies**: T1, T2, T3, T4, T5, T6.
- **Goal**: independent review of the whole feature before release.
- **Context**: this document; the diffs of tasks T1–T6.
- **Work**:
  1. Verify that the core names no agents.
  2. Verify security:
     - OpenCode server password never exposed;
     - text sanitisation toward the PTY;
     - rendering without raw HTML;
     - permissions only from an explicit click;
     - token on `chat` frames.
  3. Verify robustness to format changes (fixtures with unknown fields), performance
     (element and size limits, no re-render per delta), and the accessibility of the
     switch and the cards.
  4. Verify that the documentation and the wiki are aligned.
  5. Fix the found defects or open them as follow-ups.
- **Done when**: all the verification commands pass on the final code and any fixes are
  included.
- **Verification**: all the verification commands, plus a manual end-to-end test of the
  three agents (Terminal ↔ Chat, sending, interrupt, permission).
