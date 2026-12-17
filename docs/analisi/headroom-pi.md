# Headroom for Pi sessions — analysis and recommendation

> Analysis only: no changes to the app's code in this task.
> Verified environment: Windows, `pi` 1.6.0 (`@earendil-works/pi-coding-agent`),
> `headroom` 0.45.0 (`C:\Users\jacob\.local\bin\headroom.exe`).
> All the cited package paths are under
> `C:\Users\jacob\AppData\Roaming\npm\node_modules\@earendil-works\` (global npm).

## Summary

- **Pi does NOT read `ANTHROPIC_BASE_URL` nor `OPENAI_BASE_URL`** for the provider's
  URL: the endpoint is decided by the provider's `baseUrl` field (default hard-coded
  in the package, override only from `models.json` or an extension). The only "base
  URL" environment variable recognised is `AZURE_OPENAI_BASE_URL` (Azure only).
  Verified in the code and with a negative test.
- **A Pi extension can change the `baseUrl` at runtime** with
  `pi.registerProvider("anthropic", { baseUrl: "…" })` (or `"openai"`), without
  touching `models.json`. Verified in the code, in the documentation, and with a
  positive practical test.
- **Headroom exposes both the Anthropic API and the OpenAI format** (and passthrough
  routes for Gemini/Vertex): `/v1/messages`, `/v1/chat/completions`, `/v1/responses`.
  Verified from the output of `headroom proxy`.
- **Successful practical test**: a `pi -p` routed with a temporary `models.json` and,
  in a second test, with an `-e` extension, sent `POST /v1/messages` to the local
  proxy, which forwarded it to `api.anthropic.com` (401 response from upstream
  because the key was fake, but the request went through the proxy).
- **Recommendation**: add a neutral core contract (e.g. `ProxyRouting`) that returns
  the environment variables with which an agent chooses the proxy's endpoint. Claude
  Code returns `ANTHROPIC_BASE_URL`; Pi returns a variable read by its
  `cli-companion-notify` extension, which in turn calls
  `pi.registerProvider("anthropic", { baseUrl })`. The core stops doing
  `agent_id == CLAUDE_CODE_ID`.

---

## 1. Does Pi read `ANTHROPIC_BASE_URL` / `OPENAI_BASE_URL`?

**No.** The way Pi chooses the provider's URL is the provider's `baseUrl` field, not a
dedicated environment variable.

Evidence (verified in the installed package):

| Check | Where | What it says |
| --- | --- | --- |
| The Anthropic provider has a hard-coded default | `node_modules/@earendil-works/pi-ai/dist/providers/anthropic.js:65` | `baseUrl: "https://api.anthropic.com"` |
| The OpenAI provider has a hard-coded default | `node_modules/@earendil-works/pi-ai/dist/providers/openai.js:11` | `baseUrl: "https://api.openai.com/v1"` |
| The Anthropic client always uses `model.baseUrl` | `node_modules/@earendil-works/pi-ai/dist/api/anthropic-messages.js:972,987,1017,1028` | `baseURL: model.baseUrl` in `createClient` |
| The OpenAI Chat Completions client uses `model.baseUrl` | `node_modules/@earendil-works/pi-ai/dist/api/openai-completions.js:544` | `baseURL: model.baseUrl` |
| The OpenAI Responses client uses `model.baseUrl` | `node_modules/@earendil-works/pi-ai/dist/api/openai-responses.js:236` | `baseURL: model.baseUrl` |

The reference to `ANTHROPIC_BASE_URL` exists only **inside the vendored Anthropic
SDK** (`dist/bundle/chunks/chunk-7CBJINYJ.js`): the `BaseAnthropic` class's constructor
has `baseURL = readEnv("ANTHROPIC_BASE_URL")` as its default value. But Pi builds the
client passing **explicitly** `baseURL: model.baseUrl`, so that SDK default is never
used: `ANTHROPIC_BASE_URL` is in fact ignored by Pi's Anthropic provider.

For OpenAI, searching for `OPENAI_BASE_URL` in `dist` finds only occurrences of
`AZURE_OPENAI_BASE_URL` (substring): there's no standalone read of `OPENAI_BASE_URL`.

The `pi` help and the documentation confirm it too:

- `pi --help` ("Environment Variables" section) lists only API keys and
  `AZURE_OPENAI_BASE_URL` / `AZURE_OPENAI_RESOURCE_NAME` / `AZURE_OPENAI_API_VERSION`;
  no generic `ANTHROPIC_BASE_URL` or `OPENAI_BASE_URL`.
- `docs/environment-variables.md`: for outbound HTTP there are only `HTTP_PROXY` /
  `HTTPS_PROXY` (network proxy, not the model endpoint).
- `docs/providers.md`: for Anthropic, `ANTHROPIC_API_KEY`, `ANTHROPIC_AUTH_TOKEN`,
  `ANTHROPIC_OAUTH_TOKEN`, and workload identity federation are documented; no base URL
  variable. The only base URL via environment is `AZURE_OPENAI_BASE_URL` (Azure).

**Verified conclusion**: setting `ANTHROPIC_BASE_URL` or `OPENAI_BASE_URL` doesn't route
Pi through the proxy. Point 4 confirms it with a negative test.

---

## 2. Can a Pi extension change the `baseUrl` at runtime?

**Yes.** The extensions' public API exposes `registerProvider`, with a `ProviderConfig`
that allows `baseUrl`. You can "redirect" an existing provider by registering only the
fields to change, keeping the model catalogue, authentication, and built-in API
implementation.

Evidence:

- `ExtensionAPI` type (public): `dist/core/extensions/types.d.ts:1404`
  `registerProvider(name: string, config: ProviderConfig): void;`
  and `:1418` `unregisterProvider(name: string): void;`.
- `ProviderConfig` (public): `dist/core/extensions/types.d.ts:1459-1463`, field
  `baseUrl?: string;` ("Base URL for the API endpoint").
- Example in the docblock: `dist/core/extensions/types.d.ts:1385` comments
  `// Override baseUrl for an existing provider` with
  `pi.registerProvider("anthropic", { baseUrl: "https://proxy.example.com" });`.
- `docs/custom-provider.md`, section "Redirect an existing provider": registering only
  the fields to change keeps catalogues/authentication/API.
- `docs/models.md`, section "Configure a compatible endpoint": "To route a built-in
  provider through a proxy, set only its `baseUrl`".

Practical verification (point 4): a minimal extension loaded with `pi -e` that does
`pi.registerProvider("anthropic", { baseUrl: "http://127.0.0.1:8791" })` routed the
request through the proxy.

For cli-companion the `models.json` alternative **isn't viable**: the Pi integration's
rules (`agents/pi_agent/mod.rs`) require never modifying the user's `settings.json` or
`models.json`. The `cli-companion-notify` extension instead is already installed by the
app and doesn't touch the configuration: it's the path compatible with the constraint.

Mechanics note: registration done **in the extension's factory** (before the session
starts) is available for model selection at startup; after the initial load
`registerProvider` takes effect immediately (`dist/core/extensions/runner.js:312-328`,
comment "From this point on, provider registration/unregistration takes effect
immediately").

---

## 3. Does Headroom support only Anthropic or also OpenAI/others?

**Both.** The proxy's startup prints the routing table; for the test I used
`--no-optimize` (passthrough), but the routes are the same:

```text
Routing:
  /v1/messages                    → https://api.anthropic.com
  /v1/chat/completions            → https://api.openai.com
  /v1/responses                   → https://api.openai.com  (HTTP + WebSocket)
  /v1internal:streamGenerateContent → https://cloudcode-pa.googleapis.com
  /v1/projects/.../publishers/... → https://us-central1-aiplatform.googleapis.com
```

`headroom proxy --help` explicitly documents the two main uses:

```text
Usage with Claude Code:
    ANTHROPIC_BASE_URL=http://localhost:8787 claude

Usage with OpenAI-compatible clients:
    OPENAI_BASE_URL=http://localhost:8787/v1 your-app
```

Moreover `--backend` accepts `anthropic` (direct), `bedrock` (AWS), `openrouter`,
`anyllm`, `litellm-<provider>`; there are options to redirect the upstreams
(`--anthropic-api-url`, `--openai-api-url`, `--gemini-api-url`, `--vertex-api-url`, …).
So Headroom isn't an Anthropic-only proxy: it exposes both the Anthropic Messages
protocol and OpenAI Chat Completions/Responses (plus passthrough routes for Gemini and
Vertex).

Service endpoints: `GET /livez`, `/readyz`, `/health`, `/stats`, `/stats-history`,
`/metrics`.

---

## 4. Practical test

Goal: start `headroom proxy` on a free port, let a `pi` request pass, and observe it from
the proxy side.

### Setup

```text
headroom proxy --port 8791 --no-optimize --log-messages --log-file ./proxy.log
```

Proxy active on `http://127.0.0.1:8791` (verified with `GET /livez` → 200). I used port
8791 so as not to touch the app's proxy already running on the configured port (8787).

Fake Anthropic key `sk-ant-...` to make Pi reach the HTTP call (without a key Pi stops
earlier, with "No API key for provider: anthropic"). The real upstream answers 401
"invalid x-api-key": it costs zero and it's the confirmation that the request was
forwarded.

### Test A — override with `models.json` in a temporary `PI_CODING_AGENT_DIR`

```text
agent/models.json:
{ "providers": { "anthropic": { "baseUrl": "http://127.0.0.1:8791" } } }

PI_CODING_AGENT_DIR=<tmp>/agent ANTHROPIC_API_KEY=sk-ant-fake PI_OFFLINE=1 \
  pi -p --no-session "Reply only: OK"
```

`pi` output:

```text
401 {"type":"error","error":{"type":"authentication_error","message":"invalid x-api-key"}, ...}
```

The proxy log shows the **inbound** request and the **outbound** forwarding:

```text
event=proxy_inbound_request method=POST path=/v1/messages ...
  headers={"user-agent": "pi/1.6.0 (win32; node/v24.13.1; x64)", ...}
event=outbound_request forwarder=streaming method=POST
  path=https://api.anthropic.com/v1/messages ... source=passthrough
Upstream provider returned an error; forwarding it to the client
  status=401 url=https://api.anthropic.com/v1/messages
```

→ the path `pi → proxy → api.anthropic.com` works.

### Test B — override with an `-e` extension (without `models.json`)

```text
redirect.ts:
export default function (pi: any) {
  pi.registerProvider("anthropic", { baseUrl: "http://127.0.0.1:8791" });
}

pi -p --no-session -e ./redirect.ts "Reply only: OK"
```

Second `POST /v1/messages` request recorded by the proxy (same `user-agent: pi/1.6.0`,
same forwarding and 401 upstream).

→ the `registerProvider` API redirects the Anthropic provider at runtime, without
touching `models.json`.

### Test C — negative test: `ANTHROPIC_BASE_URL` alone doesn't route

```text
PI_CODING_AGENT_DIR=<empty tmp> ANTHROPIC_BASE_URL=http://127.0.0.1:8791 \
  ANTHROPIC_API_KEY=sk-ant-fake PI_OFFLINE=1 pi -p --no-session "Reply only: OK"
```

`pi` receives the 401 anyway, but the proxy **records no new request** (the count of
inbound `POST /v1/messages` stays unchanged). Pi called `api.anthropic.com` directly.

→ confirmation of point 1: `ANTHROPIC_BASE_URL` is ignored by Pi's Anthropic provider.

### Cleanup

I terminated **only** the proxy I started myself (port 8791); the app's proxy on 8787
stayed active and intact.

---

## 5. How to extend the core without naming agents

The architectural constraint (`agents/architecture.rs`, `tests/architecture.test.mjs`)
prevents writing an `if agent == "pi-agent"` in the core or knowing Pi's details. Today
`headroom/launch.rs` does exactly that with Claude Code (`agent_id != CLAUDE_CODE_ID`,
lines 5, 81) and with the `BASE_URL_VAR = "ANTHROPIC_BASE_URL"` constant (line 10).

### Proposed contract: `ProxyRouting`

New file `agents/contracts/proxy_routing.rs` (same pattern as the other contracts: a
trait + the types, no "unsupported" default):

```rust
/// How an agent is routed toward a provider proxy.
pub trait ProxyRouting: Sync {
    /// Environment variables to set on the agent process so it uses
    /// `base_url` as the provider endpoint. `None` = the agent isn't
    /// routable by this proxy (the session starts direct).
    fn proxy_env(&self, base_url: &str) -> Option<Vec<(String, String)>>;
}
```

Related additions (mechanical, like for every new contract):

- `agents/contracts/mod.rs`: `mod proxy_routing;` + re-export.
- `agents/contracts/capabilities.rs`: field
  `pub proxy_routing: Option<&'a dyn ProxyRouting>`, variant `Capability::ProxyRouting`,
  update of `declared()` and the serialization test.
- `agents/conformance.rs`: add `proxy_routing` to the `present` list in `core()` (so
  `declared()` stays consistent) and, optionally, a check that the returned variables
  pass `is_valid_env_name` / `is_valid_env_value`.
- `agents/testing.rs` (and `test_registry.rs`): add the field to the `FakeIntegration`s
  used in tests, as for the other contracts.

### Change to `headroom/launch.rs`

`launch_env` stops comparing `agent_id` with a constant and asks the resolved
integration for the contract:

```rust
pub fn launch_env(agent_id: &str, kind: TargetKind, patience: Patience) -> HeadroomLaunch {
    let settings = settings::current();
    if !settings.enabled || kind != TargetKind::Windows {
        return HeadroomLaunch::default();
    }
    // Resolution of the agent and its routing contract.
    let Some(proxy) = crate::agents::registry::find(agent_id).ok()
        .and_then(|i| i.capabilities().proxy_routing)
    else {
        return HeadroomLaunch::default();
    };
    let Some(env) = proxy.proxy_env(&settings.base_url()) else {
        return HeadroomLaunch::default();
    };
    // Generic "already set": for every returned variable.
    if let Some((name, _)) = env.iter().find(|(n, _)| env_override(n).is_some()) {
        return HeadroomLaunch::warn(format!(
            "Headroom is enabled but {name} is already set; the session starts without the Headroom proxy."
        ));
    }
    let url = settings.base_url();
    match ensure_proxy(&settings, patience) {
        Ensure::Ready => {}
        Ensure::Starting => return HeadroomLaunch::warn(/* as today */),
        Ensure::Failed(err) => return HeadroomLaunch::warn(unreachable_warning(&settings, &url, &err)),
    }
    HeadroomLaunch { env, warning: None }
}
```

`decide` remains the pure, testable part, but instead of `agent_id` and `parent_base_url`
it receives the contract's outcome (or a closure), so the unit tests cover: disabled,
non-Windows, agent without contract, contract giving `None`, variable already present,
proxy unreachable/starting, proxy ready. `merge_env` doesn't change.

### Change to Claude Code

New file `agents/claude_code/proxy_routing.rs` that moves the specific knowledge (today
in `headroom/launch.rs`) inside the integration:

```rust
impl ProxyRouting for ClaudeCode {
    fn proxy_env(&self, base_url: &str) -> Option<Vec<(String, String)>> {
        Some(vec![("ANTHROPIC_BASE_URL".to_string(), base_url.to_string())])
    }
}
```

Add `proxy_routing: Some(self)` in `claude_code`'s `capabilities()` and remove
`BASE_URL_VAR`/`CLAUDE_CODE_ID` from `headroom/launch.rs` (the warning becomes generic,
using the name returned by the contract).

### Change to Pi

New file `agents/pi_agent/proxy_routing.rs`:

```rust
/// Variable read by the `cli-companion-notify` extension to redirect the
/// Anthropic provider (Pi doesn't read ANTHROPIC_BASE_URL/OPENAI_BASE_URL).
const HEADROOM_BASE_URL: &str = "CLI_COMPANION_HEADROOM_BASE_URL";

impl ProxyRouting for PiAgent {
    fn proxy_env(&self, base_url: &str) -> Option<Vec<(String, String)>> {
        Some(vec![(HEADROOM_BASE_URL.to_string(), base_url.to_string())])
    }
}
```

Add `proxy_routing: Some(self)` in `pi_agent`'s `capabilities()`.

Change to `agents/pi_agent/extension.ts`: at the start of the factory (after the
`active()` guard), read the variable and register the redirect:

```ts
export default function (pi: any) {
  if (!active()) return
  const headroom = process.env.CLI_COMPANION_HEADROOM_BASE_URL
  if (headroom) {
    try { pi.registerProvider("anthropic", { baseUrl: headroom }) } catch {}
  }
  // ... rest unchanged (registerMcpServer, events, etc.)
}
```

Why it works: the extension's factory runs at Pi startup, and `registerProvider` at
that moment is available for model selection (point 2). The extension is already
installed by the Pi integration in `<agent dir>/extensions/cli-companion-notify/`; no
Pi configuration file (`settings.json`, `models.json`) is touched. Outside a managed
terminal (no `CLI_COMPANION_SESSION`) the extension stays inert, so a user's normal `pi`
doesn't change.

Choice of variable name: `CLI_COMPANION_HEADROOM_BASE_URL` is consistent with
`CLI_COMPANION_SESSION` (a core variable already read by the extension) and makes clear
it's a value set by the app, not the user. Alternatively a neutral name
`HEADROOM_PROXY_URL`; to be decided at implementation time, keeping in mind that the
variable passes through `WSLENV` on WSL.

### What to do for WSL

Today Headroom applies only to `TargetKind::Windows` (`launch.rs:81`) and the proposal
keeps that limit. The reason: `settings.base_url()` is `http://127.0.0.1:<port>`, but
inside WSL2 `127.0.0.1` is the Linux VM, not the Windows host where the proxy runs. For
WSL you'd need:

- to resolve the Windows host's address from the WSL side (the `vEthernet (WSL)`
  interface's IP, or `host.docker.internal` with "mirrored" networking, or the nameserver
  of `/etc/resolv.conf`), or
- to use the UDS socket (`headroom proxy --uds`, POSIX-only) exposed in a shared
  directory `/mnt/…`, if feasible.

It's the same limit already existing for Claude Code, so Pi introduces nothing new: WSL
remains a follow-up common to both.

---

## Implementation recommendation

1. **Add the `ProxyRouting` contract** (trait in `agents/contracts/proxy_routing.rs`,
   field in `Capabilities`, variant in `Capability`, updates to `declared()` and
   `conformance.rs`).
2. **Refactor `headroom/launch.rs`** to resolve the integration via
   `registry::find(agent_id)` and use `capabilities().proxy_routing` instead of
   `agent_id == CLAUDE_CODE_ID`; the "variable already set" check becomes generic for
   every returned variable.
3. **Move `ANTHROPIC_BASE_URL` into `claude_code/`** (new
   `claude_code/proxy_routing.rs`).
4. **In `pi_agent/`** implement `ProxyRouting` (variable
   `CLI_COMPANION_HEADROOM_BASE_URL`) and have `extension.ts` read that variable to call
   `pi.registerProvider("anthropic", { baseUrl })`.
5. **Initial scope**: Anthropic provider only on Windows, as today for Claude Code. Any
   OpenAI/other support for Pi is a later extension (the extension can register
   `"openai"` with `baseUrl + "/v1"`, because Headroom exposes `/v1/chat/completions`
   and `/v1/responses`).
6. **Documentation**: in the same change, update
   `docs/wiki/integrare-un-coding-agent.md` (the Pi section today declares an empty
   `env` in automation and doesn't mention Headroom) and `docs/DESIGN.MD` (`headroom/`
   is no longer "Claude Code only"). In this analysis-only task the two files weren't
   touched: this `docs/analisi/headroom-pi.md` is the only file of this task.

### Tests to add/update

- `headroom/launch.rs` (unit, on the pure part): today's cases rewritten in terms of
  contract/closure — disabled, non-Windows, agent without contract → default; contract
  `None` → default; variable already present → warning; proxy unreachable/starting/ready.
- `claude_code/proxy_routing.rs` (unit): returns `ANTHROPIC_BASE_URL` with the passed
  `base_url`.
- `pi_agent/proxy_routing.rs` (unit): returns `CLI_COMPANION_HEADROOM_BASE_URL`.
- `pi_agent/extension.rs` (unit): the generated `index.ts` contains the read of
  `CLI_COMPANION_HEADROOM_BASE_URL` and the call `registerProvider("anthropic", …)`.
- `agents/conformance.rs`: the new variable passes `is_valid_env_name` /
  `is_valid_env_value` and `declared()` stays consistent.
- Rust and JS architectural tests: no new violation expected (the strings
  `ANTHROPIC_BASE_URL`, `CLI_COMPANION_HEADROOM_BASE_URL`, `anthropic` sit inside their
  integrations' folders and aren't agent tokens).

### Risks and notes

- **Pi requires the extension installed**: the variable alone doesn't route Pi. If the
  `cli-companion-notify` extension isn't installed (Pi integration not
  installed/updated), the session starts direct anyway, without a specific warning. To be
  evaluated whether to report it.
- **Key/authentication**: the redirect preserves Pi's built-in authentication
  (`ANTHROPIC_API_KEY`, OAuth, etc.); don't touch `auth.json`.
- **Pi version**: the `registerProvider(name, config)` API is stable in the verified 1.x
  (1.6.0). `version.rs` already limits the integration to major 1.
- **Proxy path**: for Anthropic the `baseUrl` goes without `/v1` (the client adds
  `/v1/messages`); for OpenAI it would go with `/v1`. The extension must know this
  per-provider convention.
- **Headroom in default mode** (not `--no-optimize`) applies compression and CCR: in the
  test log a warning appeared for Pi's deferred tool `__pi_deferred_placeholder__`,
  harmless in passthrough but to be rechecked with optimization active (compression
  behaviour on Pi requests).
- **WSL**: out of the initial scope (see above); don't introduce `127.0.0.1` for WSL.

---

## What remains to be verified

- An end-to-end test with Headroom in **optimization active** mode (not passthrough) and
  a real Anthropic key: verify that compression/CCR don't break Pi's requests (in
  particular the deferred tool warning).
- Pi's **OpenAI** provider via Headroom (baseUrl `http://127.0.0.1:PORT/v1`): here only
  deduced from Headroom's routes and Pi's code, not tested.
- The extension's persistence/overwrite: make sure an extension update
  (marker/version) re-includes the Headroom logic.
- Behaviour with a custom `PI_CODING_AGENT_DIR` and on WSL (see above).
- Any interaction with `--no-extensions` / `-ne`: if the user disables the extensions,
  Pi isn't routed (consistent: without the extension there's no `registerProvider`).

## Verified / deduced distinction

- **Verified**: Pi ignores `ANTHROPIC_BASE_URL`/`OPENAI_BASE_URL` (code + negative test);
  `registerProvider` changes the `baseUrl` at runtime (code + positive test); Headroom
  exposes Anthropic and OpenAI routes (output of `headroom proxy`); the round-trip
  `pi → proxy → api.anthropic.com` (proxy log).
- **Deduced** (not tested in this task): the `ProxyRouting` contract and the files to
  touch (described, not implemented); Pi's OpenAI provider routing; behaviour with
  optimization active; operation on WSL.
