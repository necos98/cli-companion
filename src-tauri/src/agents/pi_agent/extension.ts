import { spawn } from "node:child_process"
import { dirname, join } from "node:path"
import { fileURLToPath } from "node:url"

const NOTIFY_COMMAND: string[] = __NOTIFY_COMMAND__
const AGENT_ID = __AGENT_ID__
const MCP_SERVER = __MCP_SERVER__
const MCP_COMMAND: string[] = __MCP_COMMAND__
const HOOK_TIMEOUT_MS = 10000
const STDOUT_MAX = 65536
const TEXT_MAX = 300
const PROMPT_MAX = 2000

/** Variables set by cli-companion when the session is routed through the Headroom proxy. */
const PROXY_URL_VAR = "COMPANION_PROXY_URL"
const PROXY_UPSTREAM_VAR = "COMPANION_PROXY_OPENAI_UPSTREAM"
const ANTHROPIC_UPSTREAM = "https://api.anthropic.com"
const OPENAI_APIS = ["openai-completions", "openai-responses"]

const HERE = dirname(fileURLToPath(import.meta.url))

/** Active only in a terminal managed by cli-companion. */
const active = (): boolean => Boolean(process.env.CLI_COMPANION_SESSION)

const text = (value: unknown, max = TEXT_MAX): string | undefined =>
  typeof value === "string" && value.trim() !== "" ? value.trim().slice(0, max) : undefined

const notifyArgs = (event: string): string[] => [...NOTIFY_COMMAND.slice(1), "--notify", event, AGENT_ID]

function notify(event: string, payload: Record<string, unknown>): Promise<string> {
  return new Promise((resolve) => {
    let out = ""
    let settled = false
    let timer: ReturnType<typeof setTimeout> | undefined
    const done = () => {
      if (settled) return
      settled = true
      if (timer) clearTimeout(timer)
      resolve(out)
    }
    try {
      const child = spawn(NOTIFY_COMMAND[0], notifyArgs(event), { stdio: ["pipe", "pipe", "ignore"], windowsHide: true })
      timer = setTimeout(() => {
        child.kill()
        done()
      }, HOOK_TIMEOUT_MS)
      child.stdout?.on("data", (chunk) => {
        if (out.length < STDOUT_MAX) out += String(chunk)
      })
      child.on("error", done)
      child.on("close", done)
      child.stdin?.on("error", () => {})
      child.stdin?.end(JSON.stringify(payload))
    } catch {
      done()
    }
  })
}

/** Text of a block decision written by --notify on stdout, if any. */
function continuation(stdout: string): string | undefined {
  const line = stdout.trim().split(/\r?\n/).pop() ?? ""
  try {
    return text(JSON.parse(line)?.continue, PROMPT_MAX)
  } catch {
    return undefined
  }
}

const sessionId = (ctx: any): string | undefined => {
  try {
    return text(ctx?.sessionManager?.getSessionId?.(), 200)
  } catch {
    return undefined
  }
}

const transcriptPath = (ctx: any): string | undefined => {
  try {
    return text(ctx?.sessionManager?.getSessionFile?.(), 1024)
  } catch {
    return undefined
  }
}

/** URL without case, trailing slashes and a trailing /v1, to compare upstreams. */
const normalizeUrl = (url: string): string =>
  url.trim().toLowerCase().replace(/\/+$/, "").replace(/\/v1$/, "").replace(/\/+$/, "")

/**
 * Points the providers whose upstream is the one the proxy forwards to at the proxy
 * (only `baseUrl`: models, auth and API of each provider stay as they are).
 * Anthropic Messages clients append /v1/messages, OpenAI clients append the route
 * (/chat/completions, /responses) to a base that already ends in /v1.
 */
function redirectProviders(pi: any, ctx: any): void {
  const proxy = text(process.env[PROXY_URL_VAR], 300)?.replace(/\/+$/, "")
  if (!proxy) return
  const openai = normalizeUrl(text(process.env[PROXY_UPSTREAM_VAR], 300) ?? "https://api.openai.com")
  const done = new Set<string>()
  for (const model of ctx?.modelRegistry?.getAll?.() ?? []) {
    try {
      const provider = text(model?.provider, 200)
      const base = text(model?.baseUrl, 500)
      if (!provider || !base || done.has(provider)) continue
      let target: string | undefined
      if (model.api === "anthropic-messages" && normalizeUrl(base) === ANTHROPIC_UPSTREAM) target = proxy
      else if (OPENAI_APIS.includes(model.api) && normalizeUrl(base) === openai) target = `${proxy}/v1`
      if (!target) continue
      done.add(provider)
      pi.registerProvider(provider, { baseUrl: target })
    } catch {}
  }
}

/** Chat view limits: frame line (bytes), texts, tool arguments and outputs, history entries, pending bytes. */
const CHAT_FRAME_MAX = 1000000
const CHAT_TEXT_MAX = 32768
const CHAT_ARGS_MAX = 65536
const CHAT_FIELD_MAX = 1024
const CHAT_OUTPUT_MAX = 32768
const CHAT_PATCH_MAX = 98304
const CHAT_ERROR_MAX = 4000
const CHAT_ID_MAX = 100
const CHAT_HISTORY_MAX = 400
const CHAT_PENDING_MAX = 4194304
/** Same as COMMAND_LINE_MAX in the Rust protocol: a 32 KiB message can grow to 192 KiB once JSON-escaped. */
const CHAT_COMMAND_MAX = 262144
const CHAT_SENT_MAX = 16
/** Deltas are batched for this long before being sent (one line instead of one per token). */
const CHAT_FLUSH_MS = 40
const CHAT_DELTA_MAX = 16384
/** Partial tool output is sent at most this often. */
const CHAT_TOOL_UPDATE_MS = 250
/** Delays before restarting a bridge that exited on its own. */
const CHAT_RESTART_MS = [1000, 5000, 30000]

const cut = (value: unknown, max: number): string => {
  if (typeof value !== "string") return ""
  if (value.length <= max) return value
  // Never split a surrogate pair: if the cut falls right after a high surrogate, drop it too.
  const last = max > 0 ? value.charCodeAt(max - 1) : 0
  return value.slice(0, last >= 0xd800 && last <= 0xdbff ? max - 1 : max)
}

const count = (value: unknown): number =>
  typeof value === "number" && Number.isFinite(value) && value > 0 ? Math.floor(value) : 0

/** Text of a string or of content blocks (images become a placeholder). */
function contentText(content: unknown, max: number): string {
  if (typeof content === "string") return cut(content, max)
  if (!Array.isArray(content)) return ""
  const parts = content.map((b: any) => (b?.type === "text" ? b.text : b?.type === "image" ? "[immagine]" : ""))
  return cut(parts.filter((p: unknown) => typeof p === "string" && p !== "").join("\n"), max)
}

/** Tool arguments as they are, or only their short string fields when too large. */
function boundArgs(args: unknown): unknown {
  try {
    if (JSON.stringify(args ?? null).length <= CHAT_ARGS_MAX) return args ?? null
  } catch {
    return null
  }
  const small: Record<string, unknown> = {}
  for (const [key, value] of Object.entries((args as Record<string, unknown>) ?? {})) {
    if (typeof value === "string" && value.length <= CHAT_FIELD_MAX) small[key] = value
  }
  return small
}

const patchOf = (details: any): string | undefined => {
  const patch = cut(details?.patch, CHAT_PATCH_MAX)
  return patch === "" ? undefined : patch
}

/** A session message reduced to what the chat shows; undefined = not shown. */
function chatMessage(m: any, origin?: string): Record<string, unknown> | undefined {
  const ts = count(m?.timestamp)
  switch (m?.role) {
    case "user":
      return { role: "user", ts, text: contentText(m.content, CHAT_TEXT_MAX), origin }
    case "assistant": {
      const blocks = (Array.isArray(m.content) ? m.content : []).map((b: any) => {
        if (b?.type === "text") return { k: "text", text: cut(b.text, CHAT_TEXT_MAX) }
        if (b?.type === "thinking") return { k: "thinking", text: cut(b.thinking, CHAT_TEXT_MAX) }
        if (b?.type === "toolCall")
          return { k: "tool", id: cut(b.id, CHAT_ID_MAX), name: cut(b.name, 128), args: boundArgs(b.arguments) }
        return { k: "other" }
      })
      const usage = m.usage ? { input: count(m.usage.input), output: count(m.usage.output) } : undefined
      return { role: "assistant", ts, blocks, stop: cut(m.stopReason, 40), error: cut(m.errorMessage, CHAT_ERROR_MAX), usage }
    }
    case "toolResult":
      return {
        role: "toolResult",
        ts,
        id: cut(m.toolCallId, CHAT_ID_MAX),
        name: cut(m.toolName, 128),
        output: contentText(m.content, CHAT_OUTPUT_MAX),
        error: m.isError === true,
        patch: patchOf(m.details),
      }
    case "bashExecution":
      return {
        role: "bashExecution",
        ts,
        command: cut(m.command, CHAT_ERROR_MAX),
        output: cut(m.output, CHAT_OUTPUT_MAX),
        exit: typeof m.exitCode === "number" ? m.exitCode : null,
        cancelled: m.cancelled === true,
      }
    case "custom":
      return m.display ? { role: "custom", ts, text: contentText(m.content, CHAT_TEXT_MAX) } : undefined
    case "branchSummary":
    case "compactionSummary":
      return { role: "summary", ts, text: cut(m.summary, CHAT_TEXT_MAX) }
    default:
      return undefined
  }
}

/** A session entry of the history, reduced like a message. */
function chatEntry(e: any): Record<string, unknown> | undefined {
  const ts = count(Date.parse(e?.timestamp))
  switch (e?.type) {
    case "message":
      return chatMessage(e.message)
    case "custom_message":
      return e.display ? { role: "custom", ts, text: contentText(e.content, CHAT_TEXT_MAX) } : undefined
    case "compaction":
    case "branch_summary":
      return { role: "summary", ts, text: cut(e.summary, CHAT_TEXT_MAX) }
    default:
      return undefined
  }
}

/**
 * Mirror of the session for the chat view of cli-companion. Events go to a
 * bridge process (`cli-companion --chat-bridge`) on its stdin, and only while
 * the app is attached; commands (send, abort) come back on its stdout, one
 * JSON line each (split on LF only). Started only in the interactive TUI: the
 * chat shows the session of the terminal, not those of nested runs.
 */
function chatMirror(pi: any) {
  let child: any
  let attached = false
  let stopped = false
  let restarts = 0
  let session: any
  let lost = false
  let partial: any
  let dialog: { title: string | undefined } | undefined
  let pending: { ts: number; i: number; k: string; d: string } | undefined
  let flushTimer: ReturnType<typeof setTimeout> | undefined
  const running = new Map<string, { name: string; args: unknown }>()
  const toolUpdates = new Map<string, { frame: Record<string, unknown>; timer?: ReturnType<typeof setTimeout> }>()
  const injected: { text: string; origin: string }[] = []

  const write = (frame: Record<string, unknown>) => {
    if (!attached || !child?.stdin) return
    let line: string
    try {
      line = JSON.stringify(frame)
    } catch {
      return
    }
    if (Buffer.byteLength(line, "utf8") > CHAT_FRAME_MAX) return
    if ((child.stdin.writableLength ?? 0) > CHAT_PENDING_MAX) {
      lost = true
      return
    }
    try {
      child.stdin.write(line + "\n")
    } catch {}
  }

  const flush = () => {
    if (flushTimer) clearTimeout(flushTimer)
    flushTimer = undefined
    const batch = pending
    pending = undefined
    if (batch) write({ t: "delta", ...batch })
  }

  const emit = (frame: Record<string, unknown>) => {
    if (!attached) return
    flush()
    write(frame)
  }

  const delta = (ts: number, i: number, k: string, d: unknown) => {
    if (!attached || typeof d !== "string" || d === "") return
    if (pending && (pending.ts !== ts || pending.i !== i || pending.k !== k)) flush()
    if (!pending) pending = { ts, i, k, d: "" }
    pending.d += d
    if (pending.d.length >= CHAT_DELTA_MAX) flush()
    else if (!flushTimer) flushTimer = setTimeout(flush, CHAT_FLUSH_MS)
  }

  /** Messages injected by this extension, to tell the chat where a user message came from. */
  const remember = (text: string, origin: string) => {
    injected.push({ text: text.trim(), origin })
    if (injected.length > CHAT_SENT_MAX) injected.shift()
  }

  const originOf = (message: any): string | undefined => {
    const text = contentText(message?.content, CHAT_TEXT_MAX).trim()
    const at = injected.findIndex((m) => m.text === text)
    if (at < 0) return undefined
    return injected.splice(at, 1)[0].origin
  }

  /** The whole conversation, then what is still in progress: sent at every attach. */
  const sendHistory = () => {
    if (!attached) return
    pending = undefined
    let entries: any[] = []
    try {
      entries = session?.sessionManager?.getBranch?.() ?? []
    } catch {}
    write({ t: "hist_begin" })
    for (const entry of entries.slice(-CHAT_HISTORY_MAX)) {
      const m = chatEntry(entry)
      if (m) write({ t: "hist", m })
    }
    if (partial) {
      const m = chatMessage(partial)
      if (m) write({ t: "msg_start", m })
    }
    for (const [id, tool] of running) write({ t: "tool_start", id, name: tool.name, args: boundArgs(tool.args) })
    if (dialog) write({ t: "prompt", title: dialog.title })
    let busy = false
    try {
      busy = !(session?.isIdle?.() ?? true)
    } catch {}
    write({ t: "hist_end", busy })
    lost = false
  }

  const sendFromChat = (value: unknown) => {
    const body = typeof value === "string" ? value.trim() : ""
    if (body === "") return
    remember(body, "chat")
    let idle = true
    try {
      idle = session?.isIdle?.() ?? true
    } catch {}
    const options = idle ? { expandPromptTemplates: true } : { deliverAs: "steer", expandPromptTemplates: true }
    const failed = (err: unknown) => emit({ t: "error", text: cut(`Messaggio non consegnato a Pi: ${String(err)}`, CHAT_ERROR_MAX) })
    try {
      Promise.resolve(pi.sendUserMessage(body, options)).catch(failed)
    } catch (err) {
      failed(err)
    }
  }

  const onCommand = (line: string) => {
    let command: any
    try {
      command = JSON.parse(line)
    } catch {
      return
    }
    switch (command?.t) {
      case "attach":
        attached = true
        restarts = 0
        sendHistory()
        break
      case "detach":
        attached = false
        pending = undefined
        break
      case "send":
        sendFromChat(command.text)
        break
      case "abort":
        try {
          session?.abort?.()
        } catch {}
        break
    }
  }

  const start = () => {
    if (child || stopped) return
    let proc: any
    try {
      proc = spawn(NOTIFY_COMMAND[0], [...NOTIFY_COMMAND.slice(1), "--chat-bridge", AGENT_ID], {
        stdio: ["pipe", "pipe", "ignore"],
        windowsHide: true,
      })
    } catch {
      return
    }
    child = proc
    let buffer = ""
    proc.on("error", () => {})
    proc.stdin?.on("error", () => {})
    proc.stdout?.setEncoding("utf8")
    proc.stdout?.on("data", (chunk: string) => {
      buffer += chunk
      let at: number
      while ((at = buffer.indexOf("\n")) >= 0) {
        const line = buffer.slice(0, at).replace(/\r$/, "")
        buffer = buffer.slice(at + 1)
        onCommand(line)
      }
      if (buffer.length > CHAT_COMMAND_MAX) buffer = ""
    })
    proc.on("exit", () => {
      if (child !== proc) return
      child = undefined
      attached = false
      pending = undefined
      if (stopped || restarts >= CHAT_RESTART_MS.length) return
      const timer = setTimeout(start, CHAT_RESTART_MS[restarts++])
      timer.unref?.()
    })
    // The bridge must never keep Pi alive.
    proc.unref?.()
    proc.stdin?.unref?.()
    proc.stdout?.unref?.()
  }

  const stop = () => {
    stopped = true
    attached = false
    const proc = child
    child = undefined
    try {
      proc?.stdin?.end()
    } catch {}
    try {
      proc?.kill()
    } catch {}
  }

  pi.on("session_start", async (_e: any, ctx: any) => {
    try {
      if (ctx?.mode !== "tui") return
      session = ctx
      stopped = false
      dialog = undefined
      start()
      sendHistory()
    } catch {}
  })

  pi.on("session_shutdown", async () => {
    try {
      stop()
    } catch {}
  })

  pi.on("message_start", async (e: any) => {
    try {
      const role = e?.message?.role
      if (role === "assistant") {
        partial = e.message
        return
      }
      if (role !== "user" && role !== "custom" && role !== "bashExecution") return
      const origin = role === "user" ? originOf(e.message) : undefined
      const m = chatMessage(e.message, origin)
      if (m) emit({ t: "msg_start", m })
    } catch {}
  })

  pi.on("message_update", async (e: any) => {
    try {
      partial = e?.message ?? partial
      const ev = e?.assistantMessageEvent
      const ts = count(e?.message?.timestamp)
      if (ev?.type === "text_delta") delta(ts, count(ev.contentIndex), "text", ev.delta)
      else if (ev?.type === "thinking_delta") delta(ts, count(ev.contentIndex), "thinking", ev.delta)
    } catch {}
  })

  pi.on("message_end", async (e: any) => {
    try {
      const role = e?.message?.role
      if (role === "assistant") partial = undefined
      if (role !== "assistant" && role !== "toolResult") return
      const m = chatMessage(e.message)
      if (m) emit({ t: "msg_end", m })
    } catch {}
  })

  pi.on("tool_execution_start", async (e: any) => {
    try {
      if (e?.parentToolCallId) return
      const id = cut(e?.toolCallId, CHAT_ID_MAX)
      const name = cut(e?.toolName, 128)
      running.set(id, { name, args: e?.args })
      emit({ t: "tool_start", id, name, args: boundArgs(e?.args) })
    } catch {}
  })

  pi.on("tool_execution_update", async (e: any) => {
    try {
      if (e?.parentToolCallId || !attached) return
      const id = cut(e?.toolCallId, CHAT_ID_MAX)
      const frame = { t: "tool_update", id, name: cut(e?.toolName, 128), output: contentText(e?.partialResult?.content, CHAT_OUTPUT_MAX) }
      const slot = toolUpdates.get(id)
      if (slot) {
        slot.frame = frame
        return
      }
      const entry: { frame: Record<string, unknown>; timer?: ReturnType<typeof setTimeout> } = { frame }
      entry.timer = setTimeout(() => {
        toolUpdates.delete(id)
        if (running.has(id)) emit(entry.frame)
      }, CHAT_TOOL_UPDATE_MS)
      toolUpdates.set(id, entry)
    } catch {}
  })

  pi.on("tool_execution_end", async (e: any) => {
    try {
      if (e?.parentToolCallId) return
      const id = cut(e?.toolCallId, CHAT_ID_MAX)
      running.delete(id)
      const update = toolUpdates.get(id)
      if (update?.timer) clearTimeout(update.timer)
      toolUpdates.delete(id)
      emit({
        t: "tool_end",
        id,
        name: cut(e?.toolName, 128),
        output: contentText(e?.result?.content, CHAT_OUTPUT_MAX),
        error: e?.isError === true,
        patch: patchOf(e?.result?.details),
      })
    } catch {}
  })

  pi.on("agent_settled", async (e: any) => {
    try {
      partial = undefined
      running.clear()
      emit({ t: "settled", aborted: e?.aborted === true })
      if (lost) sendHistory()
    } catch {}
  })

  pi.on("session_compact", async (e: any) => {
    try {
      emit({ t: "compaction", ok: true, reason: cut(e?.reason, 40) })
    } catch {}
  })

  pi.on("session_compact_failed", async (e: any) => {
    try {
      emit({ t: "compaction", ok: false, reason: cut(e?.reason, 40), error: cut(e?.errorMessage, CHAT_ERROR_MAX), aborted: e?.aborted === true })
    } catch {}
  })

  pi.on("ui_prompt_start", async (e: any) => {
    try {
      dialog = { title: cut(e?.title, TEXT_MAX) }
      emit({ t: "prompt", title: dialog.title })
    } catch {}
  })

  pi.on("ui_prompt_end", async () => {
    try {
      dialog = undefined
      emit({ t: "prompt_end" })
    } catch {}
  })

  return { remember }
}

export default function (pi: any) {
  if (!active()) return
  try {
    pi.registerMcpServer(MCP_SERVER, { command: MCP_COMMAND[0], args: MCP_COMMAND.slice(1), exposure: "direct" })
  } catch {}

  pi.on("resources_discover", async () => ({ skillPaths: [join(HERE, "skills")] }))

  const chat = chatMirror(pi)

  let continuing = false

  pi.on("session_start", async (e: any, ctx: any) => {
    try {
      redirectProviders(pi, ctx)
    } catch {}
    try {
      const id = sessionId(ctx)
      if (!id) return
      await notify("session-start", { session_id: id, source: e?.reason, transcript_path: transcriptPath(ctx) })
    } catch {}
  })

  pi.on("agent_before_settle", async (e: any, ctx: any) => {
    try {
      const id = sessionId(ctx)
      if (!id) return
      if (e?.outcome !== "completed") {
        continuing = false
        const message = e?.outcome === "aborted" ? "The run was interrupted." : "The run ended with an error."
        await notify("needs-input", { session_id: id, wait: "other", message })
        return
      }
      const prompt = continuation(
        await notify("finished", { session_id: id, continuing, transcript_path: transcriptPath(ctx) }),
      )
      if (prompt) {
        continuing = true
        chat.remember(prompt, "automation")
        pi.sendUserMessage(prompt, { deliverAs: "followUp" })
        return { continue: true }
      }
      continuing = false
    } catch {
      continuing = false
    }
  })

  pi.on("ui_prompt_start", async (e: any, ctx: any) => {
    try {
      const id = sessionId(ctx)
      if (!id) return
      await notify("needs-input", { session_id: id, wait: "question", message: text(e?.title) })
    } catch {}
  })

  pi.on("session_shutdown", async (e: any, ctx: any) => {
    try {
      const id = sessionId(ctx)
      if (!id) return
      await notify("session-end", { session_id: id, reason: e?.reason })
    } catch {}
  })
}
