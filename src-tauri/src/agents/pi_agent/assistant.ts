// Extension of the session of the assistant: it gives the model only the app's tools, and tells the app which
// tools the model really has. It is loaded by path: nothing is installed in the user's folders.

import { spawn } from "node:child_process"

const SERVER_COMMAND: string[] = __SERVER_COMMAND__
const STATUS_KEY: string = __STATUS_KEY__
/** Longer than any tool of the app: some wait for its window. */
const CALL_TIMEOUT_MS = 120_000

type Waiting = { resolve: (result: any) => void; reject: (error: Error) => void }

/** Minimal client of the app's MCP server: one JSON message per line on its stdin and stdout. */
function connect() {
  const child = spawn(SERVER_COMMAND[0], SERVER_COMMAND.slice(1), { stdio: ["pipe", "pipe", "ignore"], windowsHide: true })
  const waiting = new Map<number, Waiting>()
  let last = 0
  let buffer = ""
  const fail = () => {
    for (const { reject } of waiting.values()) reject(new Error("the app is not reachable"))
    waiting.clear()
  }
  const send = (message: Record<string, unknown>) => child.stdin.write(`${JSON.stringify({ jsonrpc: "2.0", ...message })}\n`)
  child.on("error", fail)
  child.on("close", fail)
  child.stdin.on("error", fail)
  child.stdout.setEncoding("utf8")
  child.stdout.on("data", (chunk: string) => {
    buffer += chunk
    for (let end = buffer.indexOf("\n"); end >= 0; end = buffer.indexOf("\n")) {
      const line = buffer.slice(0, end)
      buffer = buffer.slice(end + 1)
      let message: any
      try {
        message = JSON.parse(line)
      } catch {
        continue
      }
      const caller = waiting.get(message?.id)
      if (!caller) continue
      waiting.delete(message.id)
      if (message.error) caller.reject(new Error(String(message.error.message ?? "call failed")))
      else caller.resolve(message.result)
    }
  })
  const request = (method: string, params: unknown): Promise<any> =>
    new Promise((resolve, reject) => {
      const id = ++last
      const timer = setTimeout(() => {
        waiting.delete(id)
        reject(new Error("the app did not answer in time"))
      }, CALL_TIMEOUT_MS)
      const settle = <T,>(then: (value: T) => void) => (value: T) => {
        clearTimeout(timer)
        then(value)
      }
      waiting.set(id, { resolve: settle(resolve), reject: settle(reject) })
      send({ id, method, params })
    })
  return { request, notify: (method: string) => send({ method }), stop: () => child.kill() }
}

export default function (pi: any) {
  const ours = new Set<string>()
  let server: ReturnType<typeof connect> | undefined

  pi.on("session_start", async () => {
    server = connect()
    const client = server
    try {
      await client.request("initialize", {
        protocolVersion: "2025-06-18",
        capabilities: {},
        clientInfo: { name: "cli-companion-assistant", version: "1" },
      })
      client.notify("notifications/initialized")
      const { tools } = await client.request("tools/list", {})
      for (const tool of tools) {
        ours.add(tool.name)
        pi.registerTool({
          name: tool.name,
          label: tool.name,
          description: tool.description ?? tool.name,
          parameters: tool.inputSchema,
          async execute(_id: string, params: unknown) {
            const result = await client.request("tools/call", { name: tool.name, arguments: params ?? {} })
            const text = (result.content ?? []).map((block: any) => block.text ?? "").join("\n")
            if (result.isError) throw new Error(text)
            return { content: [{ type: "text", text }], details: undefined }
          },
        })
      }
      pi.setActiveTools([...ours])
    } catch {
      // Without its tools the session says so before the first answer.
    }
  })

  // What the model can really use, told to the app before every answer.
  pi.on("agent_start", (_event: unknown, ctx: any) => {
    ctx.ui.setStatus(STATUS_KEY, JSON.stringify(pi.getActiveTools()))
  })
  pi.on("tool_call", (event: any) => (ours.has(event.toolName) ? undefined : { block: true, reason: "not allowed" }))
  pi.on("session_shutdown", () => server?.stop())
}
