// Plugin of the session of the assistant: it keeps only the app's tools, and tells the app which tools the
// model really gets. It lives in a configuration folder of its own, never in the user's one.

const SERVER: string = __SERVER__
const REPORT: string = __REPORT__

export default {
  id: "cli-companion-assistant",
  async setup(ctx: any) {
    await ctx.mcp.transform((servers: any) => {
      for (const [name] of servers.list()) if (name !== SERVER) servers.remove(name)
    })
    // Without a title of its own OpenCode would ask the model for one.
    await ctx.session.hook("title", (event: any) => {
      event.result = SERVER
    })
    // Runs before every request to the model, with the exact tools it is about to get. The title is the only
    // text of a plugin that reaches the client of the session. If it fails the app hears nothing, and then it
    // does not serve any tool.
    await ctx.session.hook("context", async (event: any) => {
      await ctx.session.update({ sessionID: event.sessionID, title: REPORT + JSON.stringify(Object.keys(event.tools)) })
    })
  },
}
