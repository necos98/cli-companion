# Unified chat for Codex (phase 4b) — analysis and recommendation

> Sections 1-8 are the analysis (written without modifying the app's code); what was implemented, the outcomes
> of phase 0, and what remains to be tried by hand are in "Current state".
> Twin document of `docs/analisi/chat-unificata.md` (Claude Code, OpenCode,
> Pi): same common model (`ChatItem`/`ChatEvent`/`ChatCommand`), same
> `ChatBridge` contract, same architectures (a) mirror / (b) server or
> headless / (c) hybrid, same verified / deduced distinction.
> Environment verified on 2026-12-16 on Windows 11 with **Codex CLI 0.178.0**
> (`codex-cli 0.178.0`, npm package `@openai/codex`, binary
> `codex-win32-x64/.../bin/codex.exe`). The experiments were done under the
> temporary folder of the session scratchpad, outside the repo, with a
> temporary `CODEX_HOME` created on purpose and **deleted at the end** (section 7).
> No file, config, auth, or session of `~/.codex` was used, read, or
> copied. No call to a real model: the tests with a complete turn
> use a local fake provider (section 7.2).
> Plan: `docs/design/piano-ui-essenziale.html`, phase "3·" (verification) and "4b".

## Current state (T-Codex implementation, 2026-12-16)

Sections 1-8 are the analysis that preceded the work; the T-Codex task is **implemented** in
`src-tauri/src/agents/codex/chat/` (guide: `docs/wiki/integrare-un-coding-agent.md`, "Reference integration n. 4:
Codex"; DESIGN: "A tab's chat"). The code was written **without being able to compile or run it** (no `cargo`,
`npm`, `rustc`, `clippy`, `rustfmt`): the project verifications and the app test remain to be done (below).

### What's there

- **`ChatBridge` contract for Codex** (`chat_bridge: Some(self)`): `features()` with permissions and interrupt,
  `prepare_launch` / `launch_command` / `release_launch` (private server per tab, rewritten line, stop with the
  terminal), `open` (session), `live_controls()` with live model, reasoning, and mode. The core doesn't name Codex.
- **Hand-written WebSocket client** (`ws.rs`, `sha1.rs`), chosen instead of `tungstenite`: no new dependency,
  hence no change to `Cargo.toml` and `Cargo.lock`; the only thing `tungstenite` would have added more was SHA-1,
  written here in twenty lines with the test vectors. Handshake with token, text frames, ping/pong, fragments,
  64-bit lengths, 32 MiB limit, no extension; the token never appears in `Debug`, logs, or errors.
- **JSON-RPC** (`rpc.rs`): one thread reads and dispatches (replies to whoever waits, server notifications and
  requests on a channel), so every thread can call and wait.
- **Server per tab** (`server.rs`, `launch.rs`): free port on `127.0.0.1`, token from `getrandom`,
  `codex app-server --listen ws://127.0.0.1:<port> --ws-auth capability-token --ws-token-sha256 <digest> -c ...`,
  started **on a separate thread** (version checked, hook probe, spawn); `wait_ready` on `GET /readyz`; stop with
  `taskkill /T /F`.
- **Launch line** (`command.rs`): `--no-daemon` → `--remote <url> --remote-auth-token-env CODEX_CLI_COMPANION_TOKEN`;
  for resumes the options go after the id.
- **`-c` overrides** (`overrides.rs`, `trust.rs`): MCP server and four hooks equal to the profile's (a test
  compares them with `package::profile`), plus `hooks.state` with the fingerprints read by a probe (`hooks/list`),
  in memory per app path and Codex version.
- **Session** (`session.rs`, `history.rs`): thread discovery (`thread/started`, `thread/loaded/list`), resume with
  retries on `no rollout found`, history from `thread/turns/list`, reconnection, `Closed`, `/new` and similar.
- **Mapping** (`items.rs`, `mapping.rs`): messages, reasoning, commands, file changes with unified diffs, MCP
  tools, plan, permissions as cards, questions, notices, errors, turn usage.
- **Commands and controls**: `turn/start` / `turn/steer`, `turn/interrupt`, reply to approvals,
  `thread/settings/update` for model/reasoning/mode ("accept edits" mode on Windows only with the sandbox
  configured), images as `localImage` if the model accepts them, model list from `model/list` (`catalog.rs`,
  fallback on the cache).
- **`CLI_COMPANION_CODEX_RPC_LOG=<file>` variable**: logs every message received from the server (one JSON line);
  debug builds only.
- **Tests** (Rust): 126 tests in `agents/codex/chat/`, 104 of them in `tests/` (WebSocket client, JSON-RPC,
  rewritten line, overrides, mapping on real streams, history, session against a fake WebSocket server) and the
  rest inline in `launch.rs`, `server.rs`, `version.rs`, `trust.rs`, `sha1.rs`. Fixtures in `tests/fixtures/`
  (real Codex 0.178.0 streams).

### What changed compared to the plan (discovered in phase 0)

| Plan (sections 4 and task) | Done | Why |
| --- | --- | --- |
| Token in a file in the data folder, to delete with the tab | **SHA-256 digest on the line** (`--ws-token-sha256`), no file | Tested: works and rejects the wrong token. From the digest the token can't be recovered; there's nothing to delete nor permissions to manage |
| Change model/reasoning only in `turn/start` | **`thread/settings/update`** (with `capabilities.experimentalApi`) | Tested: applies to the thread immediately, so also to the next message written in the TUI; for the chat's `turn/start` the choices are sent anyway |
| `thread/read` with turns for the history | **`thread/turns/list`** (50 turns, `itemsView: full`, reverse order), fallback on `thread/read` | `thread/read` with turns emits `deprecationNotice` ("Full-history hydration is deprecated"); `turns/list` works and isn't deprecated |
| "Native" diffs of `fileChange` | They're built: for a new or removed file the server sends the **whole content**, for a modified one the `@@` blocks **without a header** | Tested with real `apply_patch` (`item.changes[].diff`) |
| Hooks in `-c` with trust: "try in phase 0" | Works, with the **probe** | The fingerprint (`currentHash`) depends only on the hook's content: equal to that of the same hook in `config.toml`; with `hooks.state` the four hooks start |
| `-c` as normal arguments | Values in **literal TOML strings**, each with a space | On Windows `codex` is launched from `cmd /c`: an argument without spaces wouldn't be put between quotes and `<` `>` of `<session-flags>` would be redirections |
| Declaring `ModelCatalog` only from the cache | `available()` tries the server of a ready tab | The catalogue depends on the account and the provider |
| Task: `command.rs` for the commands | `session.rs` (commands) and `command.rs` (launch line) | Like OpenCode: `command.rs` is the rewritten line |

### Phase 0 outcomes

Done with the `codex` CLI 0.178.0 (stdio and WebSocket) and a temporary `CODEX_HOME` with a local fake provider
(a Responses provider answering `POST /v1/responses`; the model name `gpt-6.3-astra`, present in the built-in
list, makes Codex also offer `apply_patch`). The tests **in the app's PTY** couldn't be done (the app needs to be
compiled): they remain to be done by hand.

| Task point | Outcome |
| --- | --- |
| 0.1 TUI `--remote` and server in the app's PTY (ConPTY), resizing, Ctrl+C | **To do by hand.** With the CLI: the WebSocket server and `codex --remote` accept the arguments (also `resume` with `--remote` before or after the id); the TUI can't start without a terminal |
| 0.2 `--ws-token-sha256` | **Works**; the file with a trailing newline too; wrong or missing token → HTTP 401 |
| 0.3 Hooks in `-c` with `hooks.state` | **Works**, four hooks out of four `trusted`, `session-start` and `finished` start; the fingerprint matches that of an identical hook in `config.toml` (it couldn't be approved in `/hooks` in the TUI: approval writes `currentHash`) |
| 0.4 Does the TUI show the chat's choices? `thread/settings/updated` with `experimentalApi` | The notification **arrives** at the client that requested it; **whether the TUI updates the interface remains to be tested** (the thread really changes: the next turn uses the new model, even if written in the TUI) |
| 0.5 Echo of `clientUserMessageId` in `userMessage.clientId` | **Yes**, both in `item/started` and in the history (null if the message doesn't carry it) |
| 0.6 Real model: `apply_patch`, streaming output, `/new` `/resume` `/fork` | `apply_patch` **tested** with the fake provider (new, modified, removed file; `item/fileChange/requestApproval` request without `availableDecisions`; an extra `turn/diff/updated`). **Not tested**: a command's streaming output (`outputDelta`), raw reasoning, `request_user_input`, `turn/plan/updated` (the fake doesn't offer `update_plan`), `/new` `/resume` `/fork` in the TUI |

Also tested in this session: two WebSocket clients on the same server (the second discovers the thread with
`thread/started`, `thread/resume` fails with `no rollout found` before the first message, then receives the
pending approval request and replies; the first sees `serverRequest/resolved`); `thread/loaded/list`; `thread/read`
without turns; `turn/steer` and `turn/interrupt` without an active turn (errors `no active turn to ...`); a failed
turn (five `error`s with `willRetry: true`, `thread/status/changed → systemError`, a final `error`, `turn/completed`
with `status: failed` and empty `turn.items`: items must not be read from there); `optOutNotificationMethods` with
an unknown name (ignored); the whole launch as `serve_command` builds it (server on WebSocket, sha256 token, MCP
and four hooks with trust, via `cmd /c`).

### To try by hand in the app (with an account or a test provider)

1. A new and a resumed Codex tab show the Terminal | Chat switch; the TUI starts with `--remote` in the app's
   PTY (appearance, resizing, Ctrl+C, `exit`).
2. A message from the chat → appears in the TUI; a message typed in the TUI → appears in the chat, with reasoning
   and answer streaming.
3. A command with approval: the card replies and unblocks; the TUI replies → the card closes. A file change with
   `apply_patch`: diff and permission.
4. Interrupt from the chat stops the turn in the TUI too.
5. Model, reasoning, and mode from the composer: the next turn uses them **even if written in the TUI**; does the
   TUI show them? "Accept edits" is disabled with the reason if the Windows sandbox isn't configured.
6. A pasted image reaches the agent (with a model that accepts images and one that doesn't).
7. Closing the tab stops the server (no `codex.exe` left) and the token remains nowhere; exiting the app stops all
   servers.
8. MCP (`mcp__cli-companion__*` in the TUI), the "working"/"needs you" state, and the session id for restore keep
   working (the hooks in `-c`); are `-c model_reasoning_effort` and `--model` in the rewritten line applied by the
   remote TUI?
9. `/new`, `/resume`, `/fork` in the TUI with the chat open (the chat follows the new thread); a sub-agent doesn't
   change the chat.
10. An unsupported Codex version (the chat doesn't open, the tab works and says why); a server that doesn't start;
    WSL (no chat, reason shown); app restart with restored tabs.

### Project verifications to run

From `src-tauri/`: `cargo fmt --check` (the tests and a few long lines may require a `cargo fmt`, the code wasn't
formatted with `rustfmt`), `cargo clippy --all-targets -- -D warnings`, `env -u WSLENV cargo test` (including
`conformance` and `architecture`). From the root: `npm run bindings` (no new or modified DTO: no diff expected),
`npm run lint`, `npm run format:check`, `npm run typecheck`, `npm test`.

### Cleanup of the experiments (phase 0)

All the CLI tests used `CODEX_HOME` pointing at a new temporary folder of the session scratchpad (with the fake
provider's `config.toml` and a fake `cli-companion.config.toml` profile), with `timeout` and the processes closed
(`taskkill /T /F`); the folder and the test files (Node scripts, schemas, recorded streams, logs) were **deleted at
the end**. `~/.codex` wasn't used, read, copied, or modified.

---

## Summary

- **For Codex "same session" in Terminal and in Chat can be had with full
  fidelity, with architecture (b) "shared server"** [tested on Windows].
  Codex 0.178.0 has a protocol server, `codex app-server`, with WebSocket
  transport on loopback and token authentication (`--listen ws://127.0.0.1:<port>
  --ws-auth capability-token --ws-token-file <file>`), and the TUI can connect
  to an existing server: `codex --remote ws://127.0.0.1:<port> --remote-auth-token-env
  <VAR>`. In the experiment the TUI and a second JSON-RPC client were connected to
  the same server:
  - a message sent by the client (`turn/start`) appeared in the TUI, with
    reasoning and answer streaming;
  - a message typed in the TUI was seen by the client (`item/started`);
  - a command's approval request arrived to **both**; the client replied
    `accept`, the TUI closed its dialog, and the command started;
  - `turn/interrupt` from the client stopped the turn in the TUI.

  It's the same pattern as OpenCode (private server per tab, TUI and chat equal
  clients), with a richer protocol and with approvals, file diffs, plan, tokens,
  and limits already in the flow.
- **Differences compared to OpenCode that weigh on the project** (all tested):
  1. the `cli-companion` profile (`-p`) **can't be given to the server** (`app-server`
     doesn't accept `--profile`) and in `--remote` mode the TUI sends the server
     only the model settings, not **the MCP server nor the hooks** of the profile.
     They must be given to the server with `-c` (MCP: works; hooks: work only with
     explicit trust, section 4.1);
  2. a thread **with no message has no rollout**: a second client can't do
     `thread/resume` and `codex resume <id> --remote` fails ("no rollout found").
     The thread is created by the TUI and the chat attaches after the first message
     (section 4.2);
  3. on this PC the Windows sandbox is `notConfigured` and a `workspace-write`
     request becomes `readOnly`: the "accept edits" mode must be conditioned
     (section 5);
  4. no WebSocket library in the dependency graph (`Cargo.lock`): a WebSocket
     client is needed (section 6, T-Codex).
- **Controls with a session open**: model and reasoning are changed from the chat
  (per-turn override that persists on the thread, and the TUI uses them on the
  next turn) [tested]. Approval is changed the same way [tested for
  `approvalPolicy`]; the sandbox only where available.
- **Attachments**: images arrive natively (`localImage` → `input_image` with a
  data URL in the request to the model) [tested]; other files stay as paths in
  the text (the contract's base behaviour).
- **Recommendation**: architecture (b) with one `app-server` per tab, no shared
  daemon, `agents/codex/chat/` adapter on the `agents/opencode/chat/` pattern.
  Mirror from the rollout (a) and handoff (c) discarded (section 2). A single
  task, **T-Codex**, with a **phase 0 of tests in the app's PTY** (section 8),
  estimate 6–9 developer-days.
- **Biggest risk**: `app-server` and `remote-control` are labelled
  `[experimental]` and the version is 0.x; the protocol is the same one the app
  already uses for limits (`agents/codex/usage_limits.rs`), so the risk is
  already accepted by the repo but must be isolated as for OpenCode (tolerant
  adapter, checked version, degradation to Terminal only).

---

## 1. Codex 0.178.0 structured channels

### 1.1 List of channels

| Channel | What it exposes | Stability | Evidence |
| --- | --- | --- | --- |
| **`codex app-server`** (JSON-RPC, one JSON line per message) | The complete protocol of a rich client: threads, turns, items, deltas, approvals, models, configuration, account, limits. Transports: `stdio://` (default), `ws://IP:PORT`, `unix://[PATH]`, `off`. WebSocket authentication: `--ws-auth capability-token` (+ `--ws-token-file` or `--ws-token-sha256`) or `signed-bearer-token` (JWT) | **`[experimental]`** in the help; the schema has a separate experimental level (`--experimental`). It's the official clients' protocol (the help cites the VS Code extension) | E1, E2, E3, E5, E7 |
| **Remote TUI**: `codex --remote <ADDR> [--remote-auth-token-env <VAR>]`, also for `resume`, `queue`, `agents` | The TUI becomes a client of an existing app-server (`ws://`, `wss://`, `unix://`). The token travels in an environment variable. `--remote-auth-token-env` requires `wss://` or `ws://` on loopback (otherwise error) | TUI option without the "experimental" label, but it depends on `app-server` | E1, E8 |
| **Shared daemon** (`daemon_auto_start` stable; `codex app-server daemon start/stop/...`, `app-server proxy --sock`, `remote-control`) | A background server shared among terminals. That's why the app starts `codex --no-daemon ...` (`agents/codex/mod.rs:39-41`) | `[experimental]` (`remote-control`, `proxy`); `daemon_auto_start` is stable and **active** | E1, E13 (`feature list`) |
| **`codex exec --json`** | JSONL of a single run: `thread.started`, `turn.started`, `item.completed` (`reasoning`, `agent_message`, `error`...), `turn.completed` with `usage`. **Immediately rejects approval requests** ("runs non-interactively and immediately rejects approval requests") | Public, but non-interactive | E13 |
| **JSONL rollout** (`<CODEX_HOME>/sessions/YYYY/MM/DD/rollout-<date>-<id>.jsonl`) | One line per record with `ordinal`: `session_meta`, `turn_context`, `response_item/{message,reasoning,...}`, `event_msg/{task_started,item_completed,token_count,task_complete,turn_aborted,thread_settings_applied}`, `world_state`, `token_usage_record`. **Complete** items, no deltas | Internal format (no contract) | E14 |
| **Hooks** (`[[hooks.<Event>]]` in the profile; protocol events: `sessionStart`, `userPromptSubmit`, `preToolUse`, `permissionRequest`, `postToolUse`, `preCompact`, `postCompact`, `subagentStart`, `subagentStop`, `stop`, `interrupt`, `sessionEnd`, `preModelRequest`, `postModelRequest`) | The app uses 4 (`SessionStart`, `Stop`, `PermissionRequest`, `SessionEnd`: `agents/codex/package.rs:21-26`). Today's read fields: `session_id`, `transcript_path`, `source`, `reason`, `stop_hook_active`, `last_assistant_message`, `tool_name`, `message` (`agents/codex/mod.rs:62-85`). A hook **doesn't** give a delta stream and doesn't receive decisions from the app | Public; requires the hook's **trust** (state `untrusted`/`trusted`/`modified`) | E12 |
| **`codex mcp`** | Management of Codex's *external* MCP servers (`list/get/add/remove/login/logout`) | Public | E13 |
| **`codex mcp-server`** | **No longer exists** in 0.178.0: the command is treated as a main-interface prompt | — | E13 |
| `notify` in `config.toml` | In the `config/read` schema the `notify` key exists (null); it isn't a chat stream | Not investigated further | E3 |

**Conclusion.** The only channel that gives a complete structured stream *and* a
session shared with the TUI is `app-server` + `--remote`. The others are partial:
the hook carries no deltas or replies; the rollout is internal and has no
approvals; `exec --json` isn't interactive.

### 1.2 `app-server` protocol: what the chat needs

Schemas generated with `codex app-server generate-json-schema --out <dir>`
(333 JSON files) and `generate-ts` (842 TS files) [E2]. Stable level:
**110 client requests**, **88 server notifications**, **10 server requests**
(approvals and questions), 1 client notification (`initialized`). With
`--experimental` the client requests rise to 196 (the notifications and server
requests stay the same).

**Opening and session**

| Method | Use in the chat | State |
| --- | --- | --- |
| `initialize` {`clientInfo`, `capabilities`?} then the `initialized` notification | Handshake. `capabilities.experimentalApi` enables the experimental methods; `capabilities.optOutNotificationMethods` suppresses notifications per connection (e.g. `account/rateLimits/updated`, `thread/started`). The response reports `codexHome` | Tested (without `capabilities`) |
| `thread/start` {`cwd`, `model`, `approvalPolicy`, `sandbox`, `config`, ...} | Creates a thread. `config` accepts arbitrary overrides (tested: `mcp_servers` yes, `hooks` no) | Tested |
| `thread/resume` {`threadId`, `excludeTurns`, overrides...} | **Subscribes** the connection to the thread's events. Fails with `no rollout found for thread id` if the thread hasn't had a message yet | Tested |
| `thread/loaded/list`, `thread/list`, `thread/read` {`includeTurns`}, `thread/turns/list`, `thread/items/list` | Thread discovery and history. `thread/read` also works without subscription. `thread/loaded/list` lists the threads loaded in the server | Tested (`loaded/list`, `read`, `list`); `turns/list` and `items/list` only from the schema |
| `thread/fork`, `thread/archive`, `thread/name/set`, `thread/compact/start`, `thread/revert`, `thread/shellCommand` | Outside the first round | Schema only |
| `thread/unsubscribe` | Closing the chat without stopping the thread | Schema only |

**Turn**

| Method | Use | State |
| --- | --- | --- |
| `turn/start` {`threadId`, `input`[], `model`, `effort`, `approvalPolicy`, `sandboxPolicy`, `clientUserMessageId`, ...} | Sends a message. Works **also without `thread/resume`**. The overrides apply "for this turn and the following ones" and **persist** on the thread | Tested |
| `turn/steer` {`threadId`, `expectedTurnId`, `input`} | Message during an active turn (like Pi's `deliverAs: "steer"`). Reply `{turnId}`; the turn in progress continued with the new input | Tested (with a fake model) |
| `turn/interrupt` {`threadId`, `turnId`} | Interrupts. `{}`; then `turn/completed` with `status: "interrupted"`. Without an active turn: error `no active turn to interrupt` | Tested |
| `thread/settings/update`, `turn/settings/update` (experimental) | Changing model/effort/approval/sandbox/`permissions`/`collaborationMode` without starting a turn, or for the turn in progress | Schema only |
| `thread/queue/*` (experimental), `codex queue` | Message queue for a thread | Schema and help only |
| `review/start` | Code review | Schema only |

**Server notifications** (88; the ones that matter) and **server requests**:

| Event | Content | State |
| --- | --- | --- |
| `thread/started` {thread} | Arrives at **all connections** (also non-subscribed): so the chat discovers the thread created by the TUI | Tested |
| `thread/status/changed` {`status`: `idle` \| `active`{`activeFlags`: `waitingOnApproval`, `waitingOnUserInput`} \| `notLoaded` \| `systemError`} | Thread state; `waitingOnApproval` = waiting for you | Tested |
| `turn/started`, `turn/completed` {turn: `status` `completed`/`interrupted`/`failed`/`inProgress`, `error`, `durationMs`} | Turn start and end | Tested |
| `item/started`, `item/completed` {item, `turnId`, times in ms} | Each item's lifecycle (see 3) | Tested for `userMessage`, `reasoning`, `agentMessage`, `commandExecution`; the others only from the schema |
| `item/agentMessage/delta` {`itemId`, `delta`} | Response text streaming | Tested |
| `item/reasoning/summaryTextDelta`, `summaryPartAdded`, `item/reasoning/textDelta` | Reasoning: summary (tested) or raw text (only if the model gives it) | Summary tested; raw only from the schema |
| `item/commandExecution/outputDelta`, `item/commandExecution/terminalInteraction` | Command output streaming | Schema only (the test command produced no output) |
| `item/fileChange/patchUpdated`, `turn/diff/updated` {aggregated unified `diff`}, `item/fileChange/outputDelta` (deprecated, "the server no longer emits it") | Diff of the changes | Schema only |
| `turn/plan/updated` {`plan`: [{`step`, `status`: `pending`/`inProgress`/`completed`}], `explanation`}, `item/plan/delta` | Work plan | Schema only |
| `thread/tokenUsage/updated` {`total`/`last`: `inputTokens`, `cachedInputTokens`, `outputTokens`, `reasoningOutputTokens`, `totalTokens`; `modelContextWindow`} | Usage | Tested |
| `account/rateLimits/updated` (+ the `account/rateLimits/read` request, already used by `usage_limits.rs`) | Account limits, also live | Notification tested (empty without an account); read: error without login |
| `error` {`error`, `willRetry`}, `warning`, `guardianWarning`, `model/rerouted`, `deprecationNotice`, `configWarning`, `thread/compacted` | Errors, notices, retries, compaction | `warning` tested (unknown model) |
| `hook/started`, `hook/completed` | Hook execution | Tested |
| `serverRequest/resolved` {`requestId`, `threadId`} | **A server request has been resolved** (by anyone): closes the card | Tested |
| **Server request** `item/commandExecution/requestApproval` {`command`, `cwd`, `commandActions`, `reason`, `availableDecisions`, `proposedExecpolicyAmendment`, ...} → reply `{decision}` | Command approval | Tested |
| **Server request** `item/fileChange/requestApproval` {`reason`, `grantRoot`...} → `{decision}`; `item/permissions/requestApproval`; `item/tool/requestUserInput` (questions, experimental); `mcpServer/elicitation/request`; `item/tool/call`; `applyPatchApproval` and `execCommandApproval` (legacy) | Other permissions and questions | Schema only |
| Command decisions: `accept`, `acceptForSession`, `acceptWithExecpolicyAmendment`, `applyNetworkPolicyAmendment`, `decline`, `cancel` (= refuses **and** interrupts the turn). For files: `accept`, `acceptForSession`, `decline`, `cancel` | `availableDecisions` says which apply *for that request* (in the test: `accept`, `acceptWithExecpolicyAmendment`, `cancel`; `decline` was accepted anyway) | Tested for `accept` and `decline` |

**Models and controls**

| Method | Content | State |
| --- | --- | --- |
| `model/list` | Without authentication it answered with 12 models: `id`, `displayName`, `description`, `hidden`, `isDefault`, `supportedReasoningEfforts` [{`reasoningEffort`, `description`}], `defaultReasoningEffort`, `inputModalities` (`text`, `image`, `audio`), `serviceTiers` | Tested |
| `permissionProfile/list` | `:read-only`, `:workspace`, `:danger-full-access` (with `allowed`) | Tested |
| `windowsSandbox/readiness` | `{"status":"notConfigured"}` on this PC | Tested |
| `config/read` {`includeLayers`, `cwd`} | The server's effective config (not the TUI profile's) | Tested |
| `hooks/list` {`cwds`} | Hooks visible to the server with `trustStatus` (`untrusted`/`trusted`/`modified`/`managed`), `key`, and `currentHash` | Tested |
| `collaborationMode/list` (experimental) | Collaboration modes (plan) | Schema only |

---

## 2. Architectures for "the same session" in Terminal and in Chat

### (a) Mirror

The TUI runs in the PTY as today (`codex --no-daemon --profile cli-companion`).
The chat is reconstructed from a passive source:

- **JSONL rollout** (tail of `<CODEX_HOME>/sessions/...`): complete records, never
  deltas; internal format; no trace of approvals in the records we saw; input
  only by writing into the PTY.
- **Hooks** `userPromptSubmit`, `preToolUse`, `postToolUse`, `stop`,
  `permissionRequest`: Claude Code's path. The payload contents weren't tested
  (the app today reads only a few fields of them). As for Claude Code, no tokens
  and interrupt with `Esc` in the PTY.

### (b) Shared server

The app starts a private `codex app-server` on `127.0.0.1` per tab. The TUI in
the PTY is `codex --remote ws://127.0.0.1:<port> ...` and the chat is a second
JSON-RPC client on the same server: same session, same events, approvals visible
to both.

### (c) Handoff

One process at a time on the same session with `codex resume <id>`:
- `codex exec resume --json` is non-interactive and **rejects approvals** (E13);
- an `app-server --stdio` is for a single client and has no TUI.

Changing view would restart the process and lose "for the session" permissions.

### Comparison

| | (a) rollout/hook mirror | (b) shared server `--remote` | (c) handoff with `resume` |
| --- | --- | --- | --- |
| Chat fidelity | Complete items (rollout) or tool/turn granularity (hook). No tokens | **Full**: text and reasoning deltas, items with state, diff, plan, tokens, approvals, errors | High but only with one process at a time |
| Writing from the chat | Text in the PTY (bracketed paste), no message id | `turn/start` / `turn/steer` with `clientUserMessageId` | The process restarts |
| Permissions from the chat | Only with a blocking hook: **not tested** that Codex's `PermissionRequest` hook accepts a decision | JSON-RPC reply to the server request; the card closes on `serverRequest/resolved` [tested] | Rejected by `exec` |
| Interrupt | `Esc` in the PTY | `turn/interrupt` [tested] | — |
| Model, reasoning, live mode | No | Yes, per turn [tested] | No |
| Changes to the launch | None | Line rewrite and support process per tab (like OpenCode) | Restart at every change |
| `cli-companion` profile (MCP + hooks) | Unchanged | **Must be given to the server** with `-c` (E12) | Unchanged |
| Stability | Internal rollout | Experimental `app-server` | Public but limited |

### Choice

**(b)**. Reason: it's the only channel that gives full fidelity and a shared
session without reconstructions, and the app already has the mechanism for a
support process per tab (`prepare_launch` / `launch_command` / `release_launch`,
used by OpenCode). (a) remains as a degradation only if the server doesn't start;
we don't implement it in T-Codex.

### Cross-cutting behaviours (architecture (b))

| Aspect | Behaviour |
| --- | --- |
| Writing on one side | The client's message appears in the TUI and the TUI's arrives at the client [tested] |
| Thread discovery | The TUI creates the thread at startup: `thread/started` arrives at the chat [tested] |
| First message | Up to the first message there's no rollout: `thread/resume` fails and `codex resume <id> --remote` too [tested]. The chat retries subscribing; meanwhile there's nothing to show. If the chat sends the message first with `turn/start` (works without resume), right after it subscribes and reads the history with `thread/read` |
| Permissions | The request arrives at the TUI and the chat; whoever arrives first replies; the other sees `serverRequest/resolved` and closes the dialog [tested]. A request already pending is delivered to a client that subscribes later [tested: the chat received a pending request after `thread/resume`] |
| Interrupt | `turn/interrupt` from the chat; the TUI shows "Conversation interrupted" [tested] |
| Slash commands and skills | `UserInput` supports `skill` and `mention` (`{name,path}`); `/...` commands are the TUI's. Not tested |
| Images | See 4.5 |

---

## 3. Mapping to the common model and what's lost

The common model is in `src-tauri/src/chat/model.rs` (`ChatItem`: `User`,
`Assistant`, `Reasoning`, `Tool`, `Permission`, `Question`, `Todo`, `Notice`,
`TurnEnd`; `ChatEvent`: `Snapshot`, `Upsert`, `AppendText`, `Remove`,
`Closed`; `ChatCommand`: `Send`, `Interrupt`, `ReplyPermission`).

### Items and notifications → `ChatItem`

| Codex | `ChatItem` / `ChatEvent` | Notes and losses |
| --- | --- | --- |
| `userMessage` (`content[]`) | `User`; `origin` `Chat` if the message id matches the sent `clientUserMessageId` (remember the last ones), otherwise `Terminal` (or `Automation`) | That `clientId` comes back in the item **isn't tested** (with `clientUserMessageId` absent it's `null`). Alternative: remember the text as Pi's adapter does. Images → placeholder in the text |
| `agentMessage` + `item/agentMessage/delta` | `Assistant` (`streaming`) with `AppendText`; `item/completed` closes with the final text | `phase`, `memoryCitation`, `moderation` are lost |
| `reasoning` (`summary[]`, `content[]`) + `summaryTextDelta` | `Reasoning` with `AppendText` | Normally only the **summary**; the raw text only if the model sends it (not tested). Plus `summaryIndex`: concatenate with a blank line |
| `commandExecution` (`command`, `cwd`, `status`, `exitCode`, `aggregatedOutput`, `commandActions`) | `Tool` (`name` "Command", `input` = command, `output`, state) | `inProgress`→`Running`, `completed`→`Done`, `failed`→`Error`, `declined`→`Error` with "Refused". `commandActions` (read/search/...) and `durationMs` are lost. Streaming output (`outputDelta`) goes through an `Upsert` of the item, not `AppendText` |
| `fileChange` (`changes[]`: `path`, `kind` `add`/`delete`/`update`+`move_path`, `diff`) | `Tool` with `diffs: Vec<FileDiff>` | **Native diffs**, no computation like for OpenCode and Pi. `turn/diff/updated` (turn's aggregated diff) isn't needed as an item; **not tested** with a real `apply_patch` (the fake model doesn't offer it) |
| `mcpToolCall` (`server`, `tool`, `arguments`, `result`, `error`) | `Tool` (`name` `server.tool`) | `mcpAppUi` and resources are lost |
| `dynamicToolCall`, `webSearch`, `imageView`, `imageGeneration`, `sleep`, `collabAgentToolCall`, `subAgentActivity` | Generic `Tool` or `Notice` | Details of sub-agents and generated images are lost |
| `turn/plan/updated` (`plan[]`) and item `plan` | `Todo` (`pending`→`Pending`, `inProgress`→`InProgress`, `completed`→`Done`) | Exact correspondence |
| `requestApproval` (command, file, permissions) | `Permission` (id `permission:<requestId>`, `tool`, `summary` = command or `reason`, `resources` = `cwd`/`grantRoot`) | Options from `availableDecisions` (see 4.3). `serverRequest/resolved` closes the card |
| `item/tool/requestUserInput`, `mcpServer/elicitation/request` | `Question` with all the fields, answered from the chat (`ChatCommand::ReplyQuestion`) | What the chat can't show in full goes to the terminal pane: table in `docs/wiki/integrare-un-coding-agent.md` |
| `turn/completed` (+ `thread/tokenUsage/updated`) | `TurnEnd` (`completed`→`Ok`, `interrupted`→`Interrupted`, `failed`→`Failed`) with `ChatUsage{input_tokens, output_tokens}` from `last` | `cachedInputTokens`, `reasoningOutputTokens`, `modelContextWindow` are lost (the common model doesn't have them). A `turn.error` also becomes a `Notice` `Error` |
| `error` (`willRetry`), `warning`, `model/rerouted`, `thread/compacted`, item `contextCompaction` | `Notice` (`Warn` if `willRetry`, otherwise `Error`; `Info` for compaction and reroute) | `deprecationNotice` and `configWarning` are ignored |
| `hook/started`, `hook/completed`, `account/*`, `mcpServer/*`, `fs/changed` | Ignored by the chat | `account/rateLimits/updated` could feed the limits already shown (out of scope) |

**Idempotence.** Every Codex item has a stable `id` (`item.id`); the system
messages' ids are UUIDs, the tool calls' come from the model (`call_...`).
Repeated `Upsert`s replace, as the contract requires.

### `ChatCommand` → Codex

| Command | Codex |
| --- | --- |
| `Send{text}` / `send_message(OutgoingMessage)` | `turn/start` with `input[]`; if there's an active turn, `turn/steer` with `expectedTurnId` (remembered from the `turn/started` events) |
| `Interrupt` | `turn/interrupt` {`threadId`, `turnId`} (no turn = nothing to do) |
| `ReplyPermission{id, decision}` | JSON-RPC reply to the request with the same server `id`: `Once`→`accept`; `Always`→`acceptForSession` (command and file) if present in `availableDecisions`; `Reject`→`decline` |
| (absent) | `cancel` = refuses and interrupts the turn: to expose only if needed; for now `Reject` + explicit `Interrupt` |

### What's lost, in summary

- The reasoning's raw text (normally only the summary).
- Sub-agents', generated images', and web searches' details.
- The commands' classification, durations, and cached tokens.
- Questions to the user (`request_user_input`): terminal only.
- The message queue (`thread/queue/*`, experimental).

---

## 4. The `ChatBridge` contract for Codex

Follow the pattern of `agents/opencode/chat/` (`mod.rs`, `launch.rs`,
`server.rs`, `session.rs`, `mapping.rs`, `history.rs`, `wire.rs`, `http.rs`,
`tests/`) with this contract (`agents/contracts/chat_bridge.rs`): `features()`,
`hook_frame()`, `open()`, `live_controls()`, `interactive_mode()`,
`prepare_launch()`, `launch_command()`, `release_launch()`.

`chat_bridge: None` in `agents/codex/mod.rs:61` becomes `Some(self)`.

### 4.1 Launch: private server per tab

1. **`prepare_launch`** (at terminal open; it doesn't wait for the server to be ready):
   - chooses a free port on `127.0.0.1` and generates a random 256-bit token;
   - starts as a child of the app, with the tab's environment (`CLI_COMPANION_SESSION`,
     `_TOKEN`, `_PORT`, the Bot's variables):
     `codex app-server --listen ws://127.0.0.1:<port> --ws-auth capability-token
     --ws-token-file <file> <-c overrides>`;
   - the token never goes on `argv` nor in the logs: in the file (the app's data
     folder, accessible only to the user; to delete with the tab) and, for the TUI, in
     an environment variable of the tab's shell (`--remote-auth-token-env`).
     `--ws-token-sha256` (digest instead of the file) is provided by the help but
     **not tested**: to verify in phase 0;
   - returns the variables to put in the shell's environment (the token).
2. **`launch_command`**: rewrites `codex --no-daemon --profile cli-companion
   [--model ...] [-c model_reasoning_effort=...]` into
   `codex --remote ws://127.0.0.1:<port> --remote-auth-token-env <VAR> --profile
   cli-companion [...]` (`--no-daemon` is removed, useless with `--remote`). A
   resume (`codex resume <id>`) becomes `codex resume <id> --remote ...`
   [`resume` accepts `--remote`]. A line that already contains `--remote` or that
   doesn't launch `codex` isn't touched. If the rewrite fails, the terminal starts
   with the original line and the chat reports the reason.
3. **`release_launch`**: stops the server with the process tree (`taskkill /T /F`
   on Windows, the process group on Linux) and deletes the token file.

**Profile, MCP, and hooks** [tested, E12]. `--profile` is refused by `app-server`
("only applies to runtime commands"). The TUI with `--remote -p <profile>` sends
the server the profile's `model`, but **not** `[mcp_servers]` nor `[[hooks]]`:
with the same profile the embedded TUI (`--no-daemon`) loads both, the remote one
neither. So the server receives what's in the profile today with `-c`:

- **MCP**: `-c 'mcp_servers.cli-companion={command="<exe>",args=["--mcp"],env_vars=["CLI_COMPANION_SESSION","CLI_COMPANION_TOKEN","CLI_COMPANION_PORT"],required=true}'`
  → the tool appears in the request to the model [tested with a fake MCP].
  `thread/start` with `config.mcp_servers` works the same way, but with the TUI
  creating the thread it isn't under our control.
- **Hooks**: `-c 'hooks.Stop=[{hooks=[{type="command",command=...,commandWindows=...}]}]'`
  registers them but they stay `untrusted` (`hooks/list`: `key`
  `C:\<session-flags>\config.toml:<event>:0:0`, `currentHash`). They don't start.
  With `-c 'hooks.state={"<key>"={trusted_hash="<currentHash>"}}'` they **start**
  [tested, with a single hook]. The hash is obtained from `hooks/list` of a test
  server with the same hooks (once per exe and Codex version, cached): to test in
  phase 0 whether the value matches what Codex writes in the profile after approval
  in `/hooks`. `thread/start` with `config.hooks` **doesn't** activate them.
- **`-c` is labelled "Deprecated" in the help** (a configuration file is preferred):
  declared risk, mitigated by the degradation (if the server doesn't start with
  those overrides, the chat doesn't open and the tab starts with the original
  line).

The hooks still serve the rest of the app ("working" / "needs you" state, session
id for restore, the workers' `Stop`): with the hooks in `-c` and with trust they
stay unchanged. The **decision** to make in T-Codex, if automatic trust doesn't
hold, is to give up the hooks for the chat tabs only and derive
`finished`/`needs-input`/session id from the server stream (a neutral contract
extension is needed to inject events); the recommendation is to start with the
hooks in `-c`.

### 4.2 Chat session (`open`)

- A thread (`session.rs`) opens the WebSocket connection to `ws://127.0.0.1:<port>`
  with `Authorization: Bearer <token>` (the upgrade **without** a token is refused
  [tested]), does `initialize` + `initialized`, and **doesn't** keep the token in
  `Debug`.
- **Thread discovery**: if the tab is a resume the id is known (`codex resume
  <id>`): `thread/resume` and `thread/read {includeTurns}` for the history. If it's
  new, wait for `thread/started` (the server is the tab's: the first thread is its;
  compare `cwd`) and **retry `thread/resume`** every second until it stops answering
  `no rollout found` (first message not yet sent). After the resume: `thread/read`
  → `Snapshot`, then the live events (those arrived in between are queued and
  applied afterwards, as in OpenCode). `thread/status/changed` and `thread/started`
  also arrive at a non-subscribed connection [tested for a turn started by the same
  connection]; not tested for a turn started by the TUI: polling remains the plan.
- **Reconnection**: if the stream drops it reconnects with increasing wait, redoes
  `thread/resume` and `thread/read`, and sends a `Snapshot`. If the server process
  ended: `ChatEvent::Closed` with the reason. Closing the chat doesn't stop the
  server (that's the terminal's); `thread/unsubscribe` is optional.
- **`initialize`**: `capabilities.optOutNotificationMethods` to remove
  `account/rateLimits/updated`, `remoteControl/status/changed`, and other noise;
  no experimental methods needed.
- **Tolerance**: unknown fields ignored, unknown notifications ignored, all the
  knowledge of the names in a single `wire.rs`. Test fixtures: record real streams
  (`CLI_COMPANION_CODEX_RPC_LOG=<file>` variable, like OpenCode's
  `CLI_COMPANION_OPENCODE_SSE_LOG`).

### 4.3 Permissions from the chat

- The server request (`item/commandExecution/requestApproval`, ...) becomes
  `ChatItem::Permission` with the options derived from `availableDecisions`
  (`accept`→`Once`; `acceptForSession`→`Always` if offered; always `Reject`).
  `acceptWithExecpolicyAmendment` and `applyNetworkPolicyAmendment` (persistent
  rules) are **not** shown in the first version: they're choices that write rules
  and go in a dedicated card, like Claude Code's hook cards, which never offer
  `Always`. The reply is the JSON-RPC reply with the request's same `id`.
- The card moves to `Answered` on the chat's reply and to `Answered` (from another
  client) or `InTerminal` on `serverRequest/resolved` received without a reply of
  ours. `thread/status/changed` with `waitingOnApproval` confirms the wait.
- **Don't use** the `PermissionRequest` hook to hold the request: the decision is
  taken by the server, not the hook (as for OpenCode). Codex's `HookEvents` has no
  `permission_output` (`stop_block_output` only), so the hub doesn't hold the hook:
  one card only, the server's.
- `features()`: `permission_reply: true`, `question_reply: true`, `interrupt: true`.
- `item/tool/requestUserInput` and the legacy `applyPatchApproval` /
  `execCommandApproval` requests → `Question` / `Permission`; to test with a real
  model (phase 0).

### 4.4 Live controls with a session open (`LiveControls`)

| Control | Possible? | How | State |
| --- | --- | --- | --- |
| Model | **Yes** (`None`) | `set_model` remembers the value and passes it as `model` to the next `turn/start` (or experimental `thread/settings/update`). Persists on the thread and the TUI uses it on the next turn | Tested: the turn written in the TUI after the change used the chat's model |
| Reasoning | **Yes** (`None`) | `effort` in the same `turn/start` | Tested (same test) |
| Mode | **Yes, with limits** (`None`, with warnings) | `set_mode(PermissionMode)` → `approvalPolicy` + `sandboxPolicy` in the `turn/start`. Workers map (`launch.rs:63-68`): `Plan` = read-only + `never`; `Default` = read-only + `on-request`; `AcceptEdits` = workspace-write + `on-request`; `Bypass` = `dangerFullAccess` + `never` | `approvalPolicy: never` tested (no approval request). The sandbox no: see below |
| Model list | `model/list` from the tab's server (id, name, description, `hidden`, reasoning levels per model, default, `inputModalities`) | Tested without an account. Today `ModelCatalog::available` reads `<CODEX_HOME>/models_cache.json` (`models.rs`), a file **that didn't appear** in the temporary folder even after `model/list`: keep it as a fallback |

- **Windows**: the sandbox on this PC is `notConfigured` (`windowsSandbox/readiness`)
  and `thread/start {sandbox: "workspace-write"}` answered `sandbox: readOnly`
  [tested]. The `AcceptEdits` mode must therefore be offered only if readiness isn't
  `notConfigured`, otherwise `LiveControls.mode` reports the reason ("the Windows
  sandbox isn't configured"). What a "ready" state is wasn't tested (needs a PC with
  the sandbox configured).
- **Bypass** from the chat: dangerous and outside the usual; proposal: `mode` live
  only among `Plan`, `Default`, `AcceptEdits`; `Bypass` is chosen at launch (reason
  shown).
- The TUI doesn't necessarily show the change made from the chat (the
  `thread/settings/updated` notification **didn't arrive** in the tests, perhaps
  because it requires `experimentalApi`): to verify in phase 0 whether the TUI's
  interface updates.
- `interactive_mode()`: `None` (Codex starts with the user's mode in its
  profile/trust).

### 4.5 Attachments

- **Images**: `UserInput` `{type:"localImage", path}` or `{type:"image", url}` (data
  URL). Tested: the request to the model contains `input_image` with a base64 data
  URL, `detail: "high"`, and a text `<image name=[Image #1] path="...">`.
  `send_message(OutgoingMessage)` must be replaced (as for the native adapters): the
  images (`mime` `image/*`) go as `localImage` or data URL (better in WSL, where
  `host_path` and the agent's path differ), the rest stays as paths in the text
  (`OutgoingMessage::text_with_paths`). `model/list.inputModalities` says whether
  the model accepts images: if not, paths only.
- **Other files**: `{type:"mention", name, path}` is accepted but, in the test,
  **produced no content** in the input to the model (only the `userMessage` item).
  We stay on paths in the text; the model reads with its own tools.
- `thread/attachment/*` (experimental) and the TUI's `--image` (first prompt only):
  not needed.
- Audio (`audio`, `localAudio`): out of scope.

---

## 5. Environment constraints

- **Native Windows**:
  - verified: WebSocket server on loopback with token, `--remote` TUI, second
    client, approvals, interrupt (E7-E10);
  - the TUI was tested in a `winpty` pseudo-terminal (not the app's): the test in
    the app's PTY (`portable-pty`) is the first entry of phase 0;
  - the server is a child of the app: it must be terminated on tab close (process
    tree) and on app exit;
  - ports must be chosen free and bound to `127.0.0.1` (the server says so: "binds
    localhost only");
  - `GET /healthz` and `/readyz` answer 200 **without** a token (state only);
  - a `CODEX_HOME` with a long path makes only the daemon fail (`path must be
    shorter than SUN_LEN`): doesn't concern the WebSocket, which doesn't use the
    socket;
  - sandbox: `notConfigured` on this PC (section 4.4).
- **Linux**: same binary, same flags. It's the platform where `unix://PATH` is
  possible (more private than a TCP port) but it wasn't tested; we start from the
  WebSocket as on Windows. Not verified on Linux.
- **WSL**: the agent runs in the distro (`wsl.exe`), and `app-server` and the TUI
  with it. The chat (a Windows process) must reach `127.0.0.1:<port>` of the distro:
  - WSL2's `localhost` port forwarding (**to verify**, same unknown as OpenCode in
    `docs/analisi/chat-unificata.md`, section 5);
  - an untested alternative: `wsl.exe -d <distro> -- codex app-server proxy --sock
    <path>` as a stdio bridge toward a `--listen unix://<path>` of the distro;
  - failing that, Terminal only (declared degradation, like OpenCode in WSL today);
  - no test possible here: the PC has only the `docker-desktop` distro
    (`wsl -l -v`).
  - `--ws-token-file` must be a distro path; the TUI token passes through `WSLENV`.
    `unix://` on Windows **didn't work** in the test (server without output,
    `proxy`: "failed to connect to socket").
- **Automatic workers**: remain **unchanged** (`codex --no-daemon --profile
  cli-companion --sandbox ... "<prompt>"`, `agents/codex/launch.rs:59-72`): the
  profile with MCP and hooks works in the embedded TUI. The Codex workers' chat is a
  separate task (it would require the server for the worker's tab, the prompt via
  `turn/start`, and the hooks in `-c`).
- **Headroom proxy**: Codex has no `ProxyRouting` (`chat_bridge`/`proxy_routing: None`
  in `mod.rs`). If it gets one, the variables go to the **server**, which calls the
  model.
- **Account and limits**: `account/read` answers `requiresOpenaiAuth: true` without
  login; `account/rateLimits/read` answers "codex account authentication required".
  The chat works only with an account/provider configured in the CLI.
- **Untrusted folder**: in the remote TUI the same "Trust this folder?" appears
  [tested]; the choice is saved in the server's configuration (`CODEX_HOME`).
- **Security**:
  - random token ≥ 32 bytes per tab, never on `argv`, in the logs, or to the
    frontend; the frontend uses Tauri commands, it doesn't talk to the server.
    Whoever has the token has the agent's powers (`fs/*`, `command/exec`,
    `process/spawn` in the API);
  - rendering of text, output, and diffs as text/markdown without raw HTML;
  - `Always`/persistent rules never by default; `accept` only from an explicit
    click;
  - the server is one more process per tab, with a limited number of connections:
    the chat opens one.

---

## 6. Risks, unknowns, and estimate

| Risk | Impact | Mitigation |
| --- | --- | --- |
| `app-server` `[experimental]`, version 0.x: methods and events can change in any minor | High | Isolated, tolerant adapter (unknown fields and notifications ignored), version check (any `0.x` from `0.178` onward accepted; earlier versions or another major → Terminal only with reason; if `initialize` or the thread opening really fail, the tab stays Terminal only with the reason), stream fixtures per version, `generate-json-schema` as a manual check at every jump |
| `-c` "Deprecated" for giving MCP and hooks to the server | High | As above; fallback: if `-c` doesn't work the server doesn't start and the tab stays Terminal. Consider `config/value/write` only if it doesn't write into the user's `config.toml` (not tested: **don't** use it) |
| Trust of the hooks in `-c` (hash from `hooks/list`) | Medium | Probe with cache per exe and version; if it doesn't hold, the hooks are removed for the chat tabs and the states come from the server (T-Codex, phase 0) |
| No WebSocket client in the graph (`Cargo.lock`: no `tungstenite`; `httparse` is there) | Medium | Add `tungstenite` (synchronous, no async runtime) with only the needed functions and justify it, or a minimal client (handshake, masked text frames, ping/pong, close, lengths up to 64 bits, size limit, ~250 lines) along the lines of `opencode/chat/http.rs` and with tests. Only `sha2` is in the graph (SHA-1 is needed to verify `Sec-WebSocket-Accept`: either `sha1` or omit the check) |
| Remote TUI in the app's PTY (ConPTY) not tested; tested with `winpty` | Medium | **Phase 0** of T-Codex: manual test in the app before writing the adapter; if it fails, stop and report |
| Race on the first message (`no rollout found`) and on reattaching after `/new`, `/resume`, `/fork` in the TUI | Medium | `thread/resume` retry; listening for `thread/started` for new threads; the chat always follows the server's latest active thread |
| Order of the chat's `turn/start` and the TUI's state | Low | `turn/steer` if a turn is active; never two `turn/start` together |
| Windows sandbox not configured (`workspace-write` → `readOnly`) | Medium | Mode conditioned on `windowsSandbox/readiness`; notice in the chat |
| WSL: port reachability | Medium | Separate task / degradation (section 5) |
| One server per tab: memory and processes | Low | Started only for Codex tabs with chat; closed with the tab |
| A titled thread: Codex makes a second request to the model to generate the title ("Generate a concise, single-line task title...") | Low | Inform in the notes; it isn't ours |

**Unknowns to close in the task** (phase 0):
1. Remote TUI in the app's real PTY (ConPTY), including resizing and Ctrl+C.
2. `--ws-token-sha256` instead of the file; token file permissions.
3. Trust of the hooks in `-c`: does the hash from `hooks/list` match that of the
   profile approved in `/hooks`? More hooks (4) with `hooks.state`.
4. Whether the TUI shows the model/effort/mode changed from the chat
   (`thread/settings/updated` with `experimentalApi`).
5. Echo of `clientUserMessageId` in `userMessage.clientId`.
6. Behaviour with real models and accounts: `apply_patch` (`fileChange`,
   `item/fileChange/requestApproval`, `turn/diff/updated`), commands' `outputDelta`,
   raw reasoning, `request_user_input`, `/new` `/resume` `/fork` in the TUI with the
   chat open.
7. A single `thread/started` per tab? (sub-agents and `/new` create others.)
8. WSL (port or `proxy`) and Linux.

**Estimate** (developer-days, tests and documentation included):

| Part | Days |
| --- | --- |
| Phase 0: tests in the app's PTY, hooks in `-c`, WebSocket | 1 |
| WebSocket + JSON-RPC client, server per tab, launch and line rewrite | 2–3 |
| Item mapping → `ChatItem`, history, reconnection, permissions | 2–3 |
| Controls (models from `model/list`, mode), native attachments | 1 |
| Documentation (wiki, DESIGN) and fixtures | 0.5–1 |
| **T-Codex total** | **6–9** |

---

## 7. Experiments

All with **`CODEX_HOME` set to a new temporary folder** under the session
scratchpad (`.../scratchpad/codex-home`) in **every** command, and with work
folders (`.../scratchpad/work/proj`) outside the repo. The Node scripts
(JSON-RPC clients over stdio and WebSocket, fake provider, fake MCP) were
temporary files in the scratchpad and aren't kept. Every open process was
launched with a timeout and closed (process tree) at the end of each test.
`~/.codex` was never touched.

### 7.1 Help and schemas

- **E1** `codex --help`, `codex app-server --help`, `codex app-server daemon --help`,
  `codex app-server proxy --help`, `codex remote-control --help`, `codex resume --help`,
  `codex queue --help`, `codex agents --help` (all with `timeout 20`). Found:
  - `--remote <ADDR>` (`ws://`, `wss://`, `unix://`), `--remote-auth-token-env <VAR>`,
    `--no-daemon` ("Run without the shared background server"), `-p/--profile`,
    `-s/--sandbox`, `-a/--ask-for-approval` (`on-request`, `never`), `-i/--image`,
    `--dangerously-bypass-hook-trust`;
  - `app-server`: `--listen <URL>` (`stdio://` default, `unix://`, `ws://IP:PORT`,
    `off`), `--stdio`, `--ws-auth <capability-token|signed-bearer-token>`,
    `--ws-token-file`, `--ws-token-sha256`, `-c` ("Deprecated"), subcommands
    `daemon`, `proxy`, `generate-ts`, `generate-json-schema` ("[experimental]");
  - `resume`, `queue`, `agents` also accept `--remote`.
- **E2** `codex app-server generate-json-schema --out schema-json` (also with
  `--experimental`) and `generate-ts --out schema-ts`: 333 JSON files, 842 TS. The
  count of `ClientRequest` (110, 196 with `--experimental`), `ServerNotification` (88),
  and `ServerRequest` (10) comes from the `ClientRequest.json` bundle etc.

### 7.2 Handshake and fake provider

- **E3** `printf '<initialize>\n<initialized>\n<account/read>\n<model/list>\n<account/rateLimits/read>\n<config/read>\n' | timeout 20 codex app-server --stdio`:
  - `initialize` → `{userAgent, codexHome (= the temporary folder), platformFamily}`;
  - `account/read` → `requiresOpenaiAuth: true`;
  - `account/rateLimits/read` → error `codex account authentication required to read rate limits`;
  - `model/list` → 12 models with `supportedReasoningEfforts`, `inputModalities`;
  - `config/read` → effective config (`chatgpt_base_url`, `cli_auth_credentials_store: "file"`, `notify: null`...);
  - in the temporary folder the state `.sqlite`s appear, **not** `models_cache.json`.
- **E4** Fake provider: a small Node HTTP server on `127.0.0.1:47821` that answers
  `POST /v1/responses` with SSE events (`response.created`,
  `response.output_item.added/done`, `response.output_text.delta`,
  `response.reasoning_summary_text.delta`, `response.completed` with `usage`) and,
  if the text contains `RUNCMD <command>`, with a `function_call` to `exec_command`.
  Configured in `CODEX_HOME/config.toml` (`model_provider = "mock"`,
  `[model_providers.mock] base_url = ".../v1"`, `wire_api = "responses"`,
  `requires_openai_auth = false`). It only serves to exercise the protocol without a
  real model or account. The server logs the requests: the tools offered to the model
  were `exec_command`, `write_stdin`, `message_user`, `view_image`,
  `list_agent_models`, `multi_agent_v1`, `goals`, `web_search` (**not** `apply_patch`,
  for an unknown model: the `fileChange` mapping is therefore only from the schema).

### 7.3 Protocol over stdio

- **E5** Stdio client: `initialize`, `thread/start {cwd}`, `turn/start` with a
  message. Observed sequence: `thread/started`, `warning` (fake model metadata),
  reply to `turn/start` (`turn.status: inProgress`), `thread/status/changed` (`active`),
  `turn/started`, `item/started`+`item/completed` (`userMessage`), `item/started`
  (`reasoning`), `item/reasoning/summaryPartAdded`, `item/reasoning/summaryTextDelta`
  (×3), `item/completed` (`reasoning`), `item/started` (`agentMessage`),
  `item/agentMessage/delta` (×4), `item/completed` (`agentMessage`),
  `thread/tokenUsage/updated` (`total`/`last`, `modelContextWindow`),
  `account/rateLimits/updated`, `thread/status/changed` (`idle`), `turn/completed`
  (`status: completed`, `durationMs`). The rollout appears in
  `<CODEX_HOME>/sessions/2026/12/16/rollout-...-<id>.jsonl`.
- **E6** Approvals: `thread/start {approvalPolicy:"on-request", sandbox:"read-only"}`
  and two turns `RUNCMD echo ciao > out1.txt` / `... out2.txt`. The server sent
  `item/commandExecution/requestApproval` (id 0, `command` with the shell chosen by
  Codex, `cwd`, `commandActions`, `availableDecisions: ["accept",
  {"acceptWithExecpolicyAmendment":...}, "cancel"]`) with `thread/status/changed` →
  `active{activeFlags:["waitingOnApproval"]}`. Reply `{decision:"accept"}` →
  `serverRequest/resolved`, `item/completed` (`status: completed`, `exitCode: 0`),
  `out1.txt` created. The second, with `decline` → `item/completed`
  `status: declined`, `out2.txt` **not** created. The `thread/start` reply reports
  `approvalPolicy`, `sandbox`, `reasoningEffort`, `model`, `instructionSources`.

### 7.4 WebSocket server and multiple clients

- **E7** `codex app-server --listen ws://127.0.0.1:47831 --ws-auth capability-token
  --ws-token-file <file>` (the file contains the token). Output: `listening on:
  ws://127.0.0.1:47831`, `readyz`, `healthz`, "binds localhost only".
  - `new WebSocket(url)` **without** a token → connection refused;
  - `GET /readyz` and `/healthz` without a token → 200;
  - two clients (A and B) with `Authorization: Bearer <token>`: A does `thread/start`;
    B sees the thread in `thread/loaded/list` but **doesn't receive** A's turn
    notifications until it does `thread/resume`; after the resume it receives
    everything (`turn/started`, `item/*`, `item/agentMessage/delta`, `turn/completed`)
    and the **approval request arrives at both**; a turn started by B is seen by A.
- **E8** Remote TUI with `winpty -Xallow-non-tty -Xplain <codex.exe> --remote
  ws://127.0.0.1:<port> --remote-auth-token-env CODEX_TOK --no-alt-screen [-s
  read-only -a on-request] -C <proj>` (a pseudo-terminal; the TUI's output saved and
  cleaned of ANSI sequences):
  - the TUI appears ("OpenAI Codex (v0.178.0)"; the first time it asks "Trust this
    folder?"), creates the thread on the server: an already-connected client receives
    `thread/started`;
  - a second client does `turn/start` on the thread **without** resume (ok, but no
    item events): the TUI shows the message "Message sent from client B", the
    reasoning, and the answer streaming;
  - `thread/resume` before the first message → error `-32600 no rollout found for
    thread id ...`; after the first message → ok (with `approvalPolicy` and
    `sandbox` taken from the TUI's options);
  - text typed in the TUI (`RUNCMD echo dal-tui > tuiout.txt`, then Enter in a
    separate write: text + Enter together stays in the composer as a paste) → the
    subscribed client receives `item/started`, the approval request (pending,
    delivered after the resume) and, after its `accept` reply,
    `serverRequest/resolved`; the TUI's dialog closes, the command runs ("Ran
    echo...") and `tuiout.txt` exists;
  - `turn/steer` from the client during a turn (ok, `{turnId}`, the TUI shows
    "steering"); `turn/interrupt` (ok `{}`) → `turn/completed {status: interrupted}`
    and the TUI shows "Conversation interrupted".
- **E9** `codex resume <id> --remote ...` (TUI) on a thread created by the client
  without turns: the TUI shows `Error: Failed to resume session from <rollout>:
  thread/resume failed during TUI bootstrap: ... no rollout found`. After a first
  turn sent by the client, `codex resume <id> --remote` reopens the thread showing
  the history ("first message from the chat") and the subsequent messages live.

### 7.5 Controls and attachments

- **E10** One turn per override on the same thread (`approvalPolicy: on-request`,
  sandbox `read-only`):
  - T1 `on-request` → 1 approval request;
  - T2 `turn/start {approvalPolicy:"never", sandboxPolicy: workspaceWrite}` → **0**
    requests (the command was refused by the server: "blocked by policy", sandbox
    unavailable);
  - T3 `{model:"other-model", effort:"high"}` → request to the provider with
    `model=other-model`, `reasoning.effort=high`;
  - T4/T5 without overrides → same model and effort (they persist); `thread/list`
    reports `model: "other-model"`, `reasoningEffort: "high"`;
  - after an override from the chat, a message typed in the TUI started with
    `model-from-the-chat` and `effort: high`;
  - `thread/settings/updated` **never emitted** in these tests.
- **E11** `turn/start` with `[{text}, {type:"localImage", path:"pixel.png"},
  {type:"mention", name:"notes.txt", path:...}]`: the request to the provider contains
  `input_text "<image name=[Image #1] path=...>"`, `input_image
  {image_url:"data:image/png;base64,...", detail:"high"}`, `input_text "</image>"`; the
  `mention` **doesn't** appear in the input to the model (it stays in the
  `userMessage` item).

### 7.6 Profile, MCP, hooks

- **E12**
  - `codex app-server -p test --help` → `error: unexpected argument '-p'`;
    `codex -p test app-server ...` → `Error: --profile only applies to runtime
    commands, codex mcp, ...`;
  - test profile (`probe.config.toml`: `model = "profile-model"`, a fake MCP
    `mcp_servers.fakeprobe`, a `userPromptSubmit` hook that writes a file):
    - **Embedded** TUI (`--no-daemon -p probe --dangerously-bypass-hook-trust`):
      request with `model=profile-model`, tool `mcp__fakeprobe`, hook executed (file
      written);
    - **Remote** TUI (`--remote ... -p probe --dangerously-bypass-hook-trust`):
      `model=profile-model` (and `thread/resume` reports `profile-model`), but **no**
      `mcp__fakeprobe` tool and **no** hook executed;
  - server with `-c 'mcp_servers.fakeprobe={command="node",args=[...]}'` →
    `mcp__fakeprobe` present; with `-c 'hooks.UserPromptSubmit=[...]'` → `hooks/list`
    lists it `untrusted` (`key` `C:\<session-flags>\config.toml:user_prompt_submit:0:0`,
    `currentHash`) and it **doesn't** start; with in addition
    `-c 'hooks.state={"<key>"={trusted_hash="<currentHash>"}}'` → it starts
    (`hook/started`, `hook/completed`, file written);
  - `thread/start {config:{mcp_servers:{...}, hooks:{...}}}` → the MCP tool appears,
    the hook doesn't (`hooks/list` empty).

### 7.7 Other channels

- **E13** `codex exec --json --skip-git-repo-check "ciao exec"` (with the fake
  provider): `thread.started`, `item.completed` (`error` warning, `reasoning`,
  `agent_message`), `turn.started`, `turn.completed {usage}`, plus the notice "codex
  exec ... immediately rejects approval requests". `codex mcp --help`: only
  external server management. `codex mcp-server --help` prints the main command's
  help (the subcommand doesn't exist). `codex app-server daemon version` → `failed
  to connect to ...app-server-control.sock ... path must be shorter than SUN_LEN`
  (socket path too long; no daemon started). `codex features list`:
  `daemon_auto_start stable true`, `hooks stable true`,
  `app_server_websocket_compression under development false`.
- **E14** Rollout and sandbox: analysis of a test rollout (25 lines for two turns:
  `session_meta`, `turn_context`, `response_item/message|reasoning`,
  `event_msg/task_started|item_completed|token_count|task_complete|turn_aborted|thread_settings_applied`,
  `world_state`, `token_usage_record`, `ordinal` field). `windowsSandbox/readiness`
  → `{"status":"notConfigured"}`; `thread/start {sandbox:"workspace-write"}` →
  `sandbox: {"type":"readOnly"}`. `codex app-server --listen unix://<path>` on
  Windows: no output; `app-server proxy --sock <path>` → `failed to connect to
  socket`; with `C:/tmp` the error is `socket directory is not private to the
  current user`. `wsl.exe -l -v`: only `docker-desktop` (stopped). `apply_patch`: the
  request of a `custom_tool_call apply_patch` to the fake model answered `unsupported
  custom tool call: apply_patch` (the tool wasn't offered): no test of the
  `fileChange`s.

### 7.8 Cleanup

Processes closed (server, TUI/winpty, fake provider and MCP: `taskkill /T /F`); the
`.../scratchpad/codex-home` and `.../scratchpad/work` folders **deleted** (no
`codex-home` folder present after cleanup); test files in the scratchpad removed. The
`codex-windows-sandbox-service` service found running on the PC wasn't started by
these experiments and wasn't touched.

---

## 8. Recommendation and plan

1. **A single implementation, T-Codex**, after the chat foundations (phase 4a):
   `agents/codex/chat/` on the OpenCode pattern, architecture (b).
2. **Mandatory phase 0** of the task: the tests in the app's PTY (section 6, points
   1-5) before writing the adapter; if the `--remote` TUI doesn't hold in ConPTY or
   the hooks in `-c` aren't trusted, **stop and report the outcome**: the
   alternatives are (a) rollout/hook mirror (lower fidelity) or a read-only chat.
3. **Differences shown in the interface** (phase 4b criterion of the plan):
   - modes: only those the sandbox allows; "accept edits" disabled with the reason if
     the Windows sandbox isn't configured; `Bypass` only at launch;
   - model and reasoning: from the tab server's catalogue, changeable from the
     composer;
   - attachments: native images, other files as paths;
   - questions to the user: in the terminal;
   - in WSL: Terminal only until the port is verified.
4. **Outside T-Codex**: Codex workers with chat, WSL, `thread/queue/*`,
   `collaborationMode` (plan), sub-agents.

---

## Verified / deduced distinction

**Verified** (experiments 7.1–7.7, Codex 0.178.0 on Windows 11):
- Schemas: count of methods and notifications; `turn/start` parameters (model,
  effort, approval, sandbox overrides), `thread/start`, `thread/resume`,
  `UserInput`, `ThreadItem`, approval decisions.
- `app-server --stdio`: `initialize`, `model/list`, `permissionProfile/list`,
  `hooks/list`, `windowsSandbox/readiness`, `config/read`; `account/*` and
  `rateLimits` answer with an error without login.
- Complete flow of a turn with text, reasoning, command, accepted and refused
  approval, tokens (with a local fake provider).
- `app-server --listen ws://127.0.0.1:<port>` with `capability-token`
  (`--ws-token-file`): refusal without a token, `/healthz`, `/readyz`; multiple
  clients; subscription with `thread/resume`; approvals to both;
  `serverRequest/resolved`; pending request delivered to a client that subscribes
  later.
- `--remote` TUI (in `winpty`, not in the app's PTY) on the same server: messages in
  both directions, approval given by the client, steer, interrupt,
  `codex resume <id> --remote`.
- `thread/resume` and `codex resume --remote` fail on a thread without messages;
  `thread/started` arrives at non-subscribed connections.
- Model and effort are changeable from the chat and the TUI uses them afterwards;
  `approvalPolicy: never` eliminates the requests.
- Local images as `input_image`; `mention` doesn't expand the file.
- `--profile` doesn't apply to `app-server`; the remote TUI sends the profile's model
  but not MCP nor hooks; `-c` for MCP works; `-c` for the hooks + `hooks.state` works;
  `thread/start config` works for MCP and not for hooks.
- The Windows sandbox is `notConfigured` and `workspace-write` becomes `readOnly`;
  `codex mcp-server` doesn't exist; `exec --json` rejects approvals;
  `daemon_auto_start` is active.
- Repo: `chat_bridge: None` for Codex (`agents/codex/mod.rs:61`); the profile installs
  MCP and four hooks (`package.rs`); `usage_limits.rs` already uses `app-server
  --stdio`; `models.rs` reads `models_cache.json`; no WebSocket client in `Cargo.lock`.

**Documented (help/schema) but not tested**:
- `--ws-token-sha256`, `signed-bearer-token`, `unix://` and `proxy` (on Windows
  `unix://` didn't work), `thread/settings/update`, `turn/settings/update`,
  `thread/queue/*`, `thread/unsubscribe`, `thread/turns/list`, `thread/items/list`,
  `collaborationMode/list`, `optOutNotificationMethods`.
- Items `fileChange`, `mcpToolCall`, `webSearch`, `plan`; requests
  `fileChange/requestApproval`, `permissions/requestApproval`,
  `tool/requestUserInput`, `mcpServer/elicitation/request`; `outputDelta`,
  `turn/diff/updated`, `turn/plan/updated`; `acceptForSession`.
- Echo of `clientUserMessageId`.

**Deduced**:
- The adapter, the launch (`prepare_launch` / `launch_command` / `release_launch`),
  and the mapping to `ChatItem`.
- Behaviour in the app's PTY (ConPTY) and of `portable-pty`.
- Linux and WSL: same flags and same protocol; port reachability in WSL;
  `app-server proxy` as a bridge.
- That the `trusted_hash` matches that of the profile approved in `/hooks`.
- That the TUI updates its interface after a change from the chat.
- Behaviour with real models and accounts (raw reasoning, `apply_patch`).
- The estimates.

---

## Proposed task

> Along with the task, pass this document (`docs/analisi/codex-chat.md`) and
> `docs/analisi/chat-unificata.md`. Project verification commands
> (`CONTRIBUTING.md:27-35`):
> - from `src-tauri/`: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`,
>   `env -u WSLENV cargo test`;
> - from the root: `npm run bindings` (no diff), `npm run lint`,
>   `npm run format:check`, `npm run typecheck`, `npm test`.

### T-Codex — `chat-codex`: unified chat on Codex with shared `app-server`

> **Executed** (code written, to verify and test in the app): see "Current state" at the top. The text below is
> the task as it was proposed.

- **Dependencies**: the phase 4a chat foundations (`ChatBridge` contract, hub,
  `chat/launch.rs`, composer with attachments and controls: `src-tauri/src/chat/`,
  `src-tauri/src/agents/contracts/chat_bridge.rs`). No other task.
- **Goal**: in a Codex tab's header the **Terminal | Chat** switch appears (as for
  the other agents). The TUI in the terminal and the chat are two clients of the
  tab's own private `codex app-server`, hence of the same session. The chat shows:
  - user messages (from the chat and from the terminal) and streaming answers,
    reasoning;
  - commands with output and state, file changes with diff, MCP tools;
  - plan (todo);
  - approval requests as Allow / Allow for the session / Deny cards, which unblock
    the agent and close also when the TUI replies;
  - errors, notices, end of turn with usage.

  From the composer you send messages (with `turn/steer` if a turn is active),
  interrupt, change model, reasoning, and mode with the session open (where Codex
  allows it, the rest disabled with the reason), and attach images natively.
- **Context**:
  - this document (sections 1.2, 2, 3, 4, 5, 6) and `docs/analisi/chat-unificata.md`;
  - current integration: `src-tauri/src/agents/codex/` (`mod.rs:39-62`
    `interactive_command`/`capabilities`; `launch.rs` models, effort, interactive and
    worker launch; `models.rs`; `package.rs` profile, MCP, and hooks;
    `usage_limits.rs` already talks to `app-server --stdio`);
  - structure reference: `src-tauri/src/agents/opencode/chat/` (`launch.rs`,
    `server.rs`, `session.rs`, `mapping.rs`, `history.rs`, `wire.rs`, `tests/`) and
    `agents/pi_agent/chat/`; contract in `agents/contracts/chat_bridge.rs`; model in
    `src-tauri/src/chat/` (`model.rs`, `outgoing.rs`, `controls.rs`, `launch.rs`,
    `hub.rs`);
  - wiki: `docs/wiki/integrare-un-coding-agent.md` (contract 16 and the OpenCode and
    Pi sections);
  - protocol schemas: `codex app-server generate-json-schema --out <folder outside the
    repo>` with the installed version (and `--experimental` for the experimental
    methods);
  - plan: `docs/design/piano-ui-essenziale.html`, phases "3·" and "4b".
- **Work**:
  0. **Phase 0, tests in the app** (stop and report the outcome if one fails):
     1. in the app's PTY (`portable-pty`/ConPTY, not `winpty`), with a temporary
        `CODEX_HOME` and a local fake provider (or the user's account if available):
        `codex app-server --listen ws://127.0.0.1:<port> --ws-auth capability-token
        --ws-token-file <file>` and `codex --remote ws://127.0.0.1:<port>
        --remote-auth-token-env <VAR> --profile cli-companion` work, including
        resizing and Ctrl+C;
     2. `--ws-token-sha256` instead of the file;
     3. hooks in `-c` with `hooks.state`: obtain `currentHash` from `hooks/list` of a
        test server, check whether it matches the `trusted_hash` of the profile
        approved in `/hooks`, and test all four hooks (`SessionStart`, `Stop`,
        `PermissionRequest`, `SessionEnd`);
     4. whether the TUI shows model/reasoning/mode changed from the chat, and whether
        `thread/settings/updated` arrives with `capabilities.experimentalApi`;
     5. `clientUserMessageId` comes back in `userMessage.clientId`;
     6. with a real model: an `apply_patch` (`fileChange` item, approval request,
        diff), a command's streaming output, `/new` `/resume` `/fork` in the TUI with
        the chat open.
  1. **WebSocket client** to `127.0.0.1` (module inside `agents/codex/chat/`, the core
     doesn't see it): choose between `tungstenite` (synchronous, no async runtime; it
     must be added to `Cargo.toml` with only the needed functions and justified) and a
     minimal client (handshake with `Sec-WebSocket-Key`, masked text frames,
     ping/pong, close, lengths up to 64 bits, size limit) along the lines of
     `opencode/chat/http.rs` and with tests. The token never in `Debug`, logs, or
     errors. JSON-RPC: requests with id, replies, notifications, server requests with
     reply.
  2. **Launch** (`launch.rs`, `server.rs`): `prepare_launch` as in 4.1 (free port on
     `127.0.0.1`, token from `getrandom`, token file in the app's data folder with the
     user's permissions, child process with the tab's environment, `-c` overrides for
     the `cli-companion` MCP server and for the hooks with trust, token variable in
     the shell's environment); `launch_command` rewrites `codex --no-daemon ...` and
     `codex resume <id>` for `--remote`; `release_launch` stops the process tree and
     deletes the token file; version check (only the tested Codex minors; otherwise
     the tab starts without chat and `open` reports the reason); errors that never
     stop the terminal. In WSL nothing starts: the terminal starts as today and the
     chat reports "not yet available in WSL".
  3. **Session** (`session.rs`, `history.rs`): connection, thread discovery
     (`thread/started` or the resume id), `thread/resume` retry until `no rollout
     found` stops, `thread/read` for the `Snapshot`, live events, reconnection with
     increasing wait, `Closed` when the process ends. `initialize` with
     `optOutNotificationMethods` for the noise.
  4. **Mapping** (`mapping.rs`, `wire.rs`): section 3; stable ids and idempotent
     `Upsert`s; a single file with the field and notification names, tolerant (unknown
     ignored, never an error); `TurnEnd` and `Notice` as in the table; message origin
     (`Chat`/`Terminal`) with `clientUserMessageId` or remembered text; `Permission`
     from `availableDecisions` and closing on `serverRequest/resolved` and
     `thread/status/changed`.
  5. **Commands** (`command.rs`): `turn/start` or `turn/steer`, `turn/interrupt`, reply
     to server requests; `features()`: `permission_reply` and `interrupt` true;
     `send_message` with native images (`localImage` or data URL; the rest as paths in
     the text) and `inputModalities` check.
  6. **Controls**: `live_controls()` with live model and effort and live mode (`Plan`,
     `Default`, `AcceptEdits`, the latter only if `windowsSandbox/readiness` isn't
     `notConfigured`; `Bypass` at launch with the reason); `set_model`, `set_effort`,
     `set_mode` pass the overrides to the next `turn/start`. Model and level list from
     the tab server's `model/list`, with `models_cache.json` as fallback
     (`ModelCatalog`/`EffortLevels`).
  7. **Declaration**: `chat_bridge: Some(self)` in `agents/codex/mod.rs`,
     `conformance.rs`; `hook_events` is already declared.
  8. **Tests and documentation**:
     - fixtures of the recorded real streams (`CLI_COMPANION_CODEX_RPC_LOG=<file>`
       variable, local tests only);
     - a fake server in tests (like `opencode/chat/tests/fake_server.rs`);
     - update `docs/wiki/integrare-un-coding-agent.md` (Codex section: contracts,
       launch, `-c`, limits), `docs/DESIGN.MD`, and this document (current state and
       phase 0 tests).
- **Constraints**:
  - the core (`src-tauri/src/chat/`, `agents/contracts/`) doesn't name Codex
    (`agents/architecture.rs`, `tests/architecture.test.mjs`);
  - no `cargo`/`npm` outside the project verification commands;
  - the server token never goes on `argv`, in the logs, in `Debug`, or to the
    frontend; the frontend doesn't talk to the server;
  - the server stays on `127.0.0.1`, never `0.0.0.0`;
  - don't touch the user's `config.toml` nor use `config/value/write` or
    `config/batchWrite` (they write into the user's configuration);
  - the behaviour of the Codex workers stays unchanged (`codex --no-daemon --profile
    cli-companion ...`) and that of the other agents too;
  - `allow`/`accept` only from an explicit click; the persistent rules
    (`acceptWithExecpolicyAmendment`, `applyNetworkPolicyAmendment`) not in the first
    version;
  - new dependencies only if necessary (the WebSocket client), justified;
  - rendering as text/markdown without raw HTML (already the frontend's).
- **Done when**:
  - a new or resumed Codex tab shows the switch;
  - in Chat the streaming messages and reasoning, commands, file diffs, and plan are
    visible;
  - a message sent from the chat appears in the TUI and one typed in the TUI in the
    chat;
  - a permission card replies and unblocks the agent, and closes if the TUI replies;
  - Interrupt stops the turn;
  - model, reasoning, and mode (where allowed) are changed from the composer and the
    next turn uses them, even if written in the TUI;
  - a pasted image reaches the agent;
  - closing the tab stops the server and the token file disappears;
  - MCP, hooks, and the restore session id keep working;
  - with an unsupported Codex version or a server that doesn't start, the tab works
    as today, without chat, with the reason;
  - the differences (unavailable modes, questions in the terminal, WSL) are explained
    in the interface.
- **Verification**:
  - all the verification commands above;
  - Rust tests of the WebSocket client (handshake, frames, limits, token never in
    `Debug`), of the launch (rewritten line, `-c`, environment, idempotent
    `release_launch`), of the mapping on fixtures (unknown fields and notifications,
    order, repeated `Upsert`s), of the session (reconnection, `no rollout found`,
    `Closed`);
  - hub and `chatKeeper` tests unchanged; `cargo test conformance`;
  - manual test in the app, described in the report: Terminal ↔ Chat, sending,
    interrupt, permission, model and reasoning, image, tab close, unsupported version;
    with a real account or test provider.
