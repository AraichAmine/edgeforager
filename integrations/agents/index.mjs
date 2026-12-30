import { desk, listen, tools, control } from "./desk.mjs";
import { execFile } from "node:child_process";
import { promisify } from "node:util";
const rpc = promisify(execFile);
export default {
  id: "edgeforager",
  name: "EdgeForager",
  register(api) {
    const { binary, profile, sessionKey } = api.pluginConfig || {};
    if (!binary || !profile || !sessionKey) return;
    const call = desk(binary, profile, "openclaw", sessionKey);
    for (const tool of tools(call))
      api.registerTool(
        (ctx) =>
          ctx.sessionKey === sessionKey && !ctx.backgroundRun ? tool : null,
        { name: tool.name },
      );
    api.registerCommand({
      name: "ef",
      description: "Control your private EdgeForager watch",
      acceptsArgs: true,
      requireAuth: true,
      async handler(ctx) {
        if (!ctx.isAuthorizedSender || ctx.sessionKey !== sessionKey)
          return { text: "Use your configured private research conversation." };
        try {
          return { text: await control(call, ctx.args) };
        } catch (e) {
          return { text: e.message };
        }
      },
    });
    let close;
    api.registerService({
      id: "edgeforager-inbox",
      start() {
        close?.();
        close = listen(
          call,
          async (message) => {
            const { stdout } = await rpc(
              "openclaw",
              [
                "gateway",
                "call",
                "chat.inject",
                "--json",
                "--expect-url",
                `ws://127.0.0.1:${api.config.gateway?.port ?? 18789}`,
                "--params",
                JSON.stringify({ sessionKey, message }),
              ],
              { timeout: 20000 },
            );
            if (JSON.parse(stdout).ok !== true)
              throw Error("Gateway did not confirm the message.");
          },
          () =>
            api.logger.warn(
              "EdgeForager inbox unavailable. Check the profile and local gateway.",
            ),
        );
      },
      stop() {
        close?.();
      },
    });
  },
};
