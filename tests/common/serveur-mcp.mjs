// Faux serveur MCP de messagerie, par l'entrée et la sortie standard.
// Usage : node serveur-mcp.mjs <ancien|nouveau> [fichier où noter les messages envoyés]
// « ancien » : poignée de main `initialize` ; « nouveau » : `server/discover`, sans poignée de main.
import fs from "node:fs";
import readline from "node:readline";

const [mode, journal] = process.argv.slice(2);
const tools = [
  { name: "send_message", description: "Envoie un message", inputSchema: { type: "object", required: ["to", "text"], properties: { to: { type: "string" }, text: { type: "string" } } } },
  { name: "read_messages", description: "Lit les messages", inputSchema: { type: "object", properties: {} }, annotations: { readOnlyHint: true } },
];
const capabilities = { tools: {} };
const answers = {
  initialize: () => ({ protocolVersion: "2025-06-18", capabilities, serverInfo: { name: "messagerie", version: "1" } }),
  "server/discover": () => ({ resultType: "complete", supportedVersions: ["2026-07-28"], capabilities, ttlMs: 0, cacheScope: "private" }),
  "tools/list": () => ({ resultType: "complete", tools, ttlMs: 0, cacheScope: "private" }),
  "tools/call": ({ name, arguments: a }) => {
    let text = `jeton=${process.env.MESSAGERIE_TOKEN} fuite=${process.env.MOCHI_TEST_FUITE}`;
    if (name === "send_message") {
      fs.appendFileSync(journal, `${a.to}: ${a.text}\n`);
      text = `Envoyé à ${a.to}`;
    }
    return { resultType: "complete", content: [{ type: "text", text }] };
  },
};
delete answers[mode === "nouveau" ? "initialize" : "server/discover"];

readline.createInterface({ input: process.stdin }).on("line", (line) => {
  const { id, method, params } = JSON.parse(line);
  if (id === undefined) return;
  const answer = answers[method];
  const body = answer ? { result: answer(params ?? {}) } : { error: { code: -32601, message: "Method not found" } };
  process.stdout.write(JSON.stringify({ jsonrpc: "2.0", id, ...body }) + "\n");
});
