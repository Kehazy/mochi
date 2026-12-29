// Lance la vraie application avec un profil temporaire, un faux fournisseur IA local, et la pilote
// par de vrais évènements souris et clavier.
import { spawn } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import os from "node:os";
import path from "node:path";

export const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

/** `reply(body)` renvoie `{ text, calls, hang, delay }` au format simplifié. */
export async function launch(exe, shots, reply, { env = () => ({}), route = () => undefined, review = "{}" } = {}) {
fs.mkdirSync(shots, { recursive: true });
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "mochi-e2e-"));
let turn = 0;
const server = http.createServer((req, res) => {
  const file = route(req.url, base);
  if (file !== undefined) return res.end(file);
  if (req.url.startsWith("/v1/models")) {
    res.setHeader("content-type", "application/json");
    return res.end(JSON.stringify({ data: [{ id: "claude-opus-5-6", display_name: "Claude Opus 5.6" }, { id: "claude-sonnet-5-6", display_name: "Claude Sonnet 5.6" }] }));
  }
  let raw = "";
  req.setEncoding("utf8").on("data", (d) => (raw += d)).on("end", async () => {
    const body = JSON.parse(raw);
    const reviewing = /bilan d'un travail terminé|You review finished work/.test(JSON.stringify(body.system ?? ""));
    const step = (reviewing ? { text: review } : reply(body)) ?? { text: "Fin du scénario." };
    const n = ++turn;
    if (step.delay) await sleep(step.delay);
    res.setHeader("content-type", "text/event-stream");
    const send = (e) => res.write(`event: ${e.type}\ndata: ${JSON.stringify(e)}\n\n`);
    send({ type: "message_start", message: { usage: { input_tokens: 1200, output_tokens: 1 } } });
    let index = 0;
    if (step.text) {
      send({ type: "content_block_start", index, content_block: { type: "text", text: "" } });
      for (const text of step.text.match(/[\s\S]{1,12}/g)) {
        send({ type: "content_block_delta", index, delta: { type: "text_delta", text } });
        await sleep(15);
      }
      index++;
    }
    if (step.hang) return;
    for (const [name, input] of step.calls ?? []) {
      send({ type: "content_block_start", index, content_block: { type: "tool_use", id: `toolu_${n}_${index}`, name, input: {} } });
      send({ type: "content_block_delta", index, delta: { type: "input_json_delta", partial_json: JSON.stringify(input) } });
      index++;
    }
    send({ type: "message_delta", delta: { stop_reason: step.calls ? "tool_use" : "end_turn" }, usage: { output_tokens: 90 } });
    send({ type: "message_stop" });
    res.end();
  });
});
await new Promise((r) => server.listen(0, "127.0.0.1", r));
const base = `http://127.0.0.1:${server.address().port}`;

const port = 9333;
const app = spawn(exe, [], {
  stdio: "ignore",
  env: { ...process.env, MOCHI_UPDATE_URL: "http://127.0.0.1:9/", MOCHI_UPDATE_KEY: "aucune", ...env(base), MOCHI_PROFILE_DIR: path.join(tmp, "profil"), WEBVIEW2_USER_DATA_FOLDER: path.join(tmp, "webview") },
});

let ws, id = 0;
const pending = new Map(), problems = [];
const cdp = (method, params = {}) => new Promise((resolve, reject) => {
  pending.set(++id, { resolve, reject });
  ws.send(JSON.stringify({ id, method, params }));
});
const run = async (expression) => {
  const r = await cdp("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
  if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text);
  return r.result.value;
};
const until = async (what, expression, ms = 15000) => {
  for (const end = Date.now() + ms; Date.now() < end; await sleep(80)) if (await run(expression)) return;
  await shot("echec");
  throw new Error(`Attendu en vain : ${what}`);
};
const has = (text) => until(`« ${text} »`, `!!document.body?.innerText.includes(${JSON.stringify(text)})`);
const find = (name) => `[...document.querySelectorAll("button,[role=switch],input,textarea,select")].filter(e => e.offsetParent && !e.disabled).find(e => (e.getAttribute("aria-label") || e.innerText || "").trim().startsWith(${JSON.stringify(name)}))`;
// Vrais évènements souris et clavier, comme un utilisateur.
const click = async (name) => {
  await until(`bouton « ${name} »`, `!!${find(name)}`);
  await run(`${find(name)}.scrollIntoView({block:"center"})`);
  await sleep(250);
  const { x, y } = await run(`(() => { const r = ${find(name)}.getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 }; })()`);
  for (const type of ["mousePressed", "mouseReleased"]) await cdp("Input.dispatchMouseEvent", { type, x, y, button: "left", clickCount: 1 });
};
const key = async (k, code) => {
  await cdp("Input.dispatchKeyEvent", { type: "keyDown", key: k, windowsVirtualKeyCode: code, ...(k === "Enter" ? { text: "\r" } : {}) });
  await cdp("Input.dispatchKeyEvent", { type: "keyUp", key: k, windowsVirtualKeyCode: code });
};
const type = async (name, text) => {
  await click(name);
  await cdp("Input.insertText", { text });
};
const shot = async (name) => {
  await sleep(350);
  const { data } = await cdp("Page.captureScreenshot", { format: "png" });
  fs.writeFileSync(path.join(shots, `${name}.png`), Buffer.from(data, "base64"));
};
const equal = (a, b, what) => {
  if (a !== b) throw new Error(`${what} : ${JSON.stringify(a)} au lieu de ${JSON.stringify(b)}`);
  console.log("ok ", what);
};
const connect = async () => {
  for (let i = 0; i < 100; i++, await sleep(150)) {
    const page = await fetch(`http://127.0.0.1:${port}/json`).then((r) => r.json()).then((l) => l.find((t) => t.type === "page"), () => null);
    if (!page) continue;
    ws = new WebSocket(page.webSocketDebuggerUrl);
    await new Promise((r) => (ws.onopen = r));
    ws.onmessage = (m) => {
      const d = JSON.parse(m.data);
      if (d.id) {
        const p = pending.get(d.id);
        pending.delete(d.id);
        d.error ? p.reject(new Error(d.error.message)) : p.resolve(d.result);
      } else if (d.method === "Runtime.exceptionThrown") problems.push(d.params.exceptionDetails.exception?.description ?? d.params.exceptionDetails.text);
      else if (d.method === "Runtime.consoleAPICalled" && d.params.type === "error") problems.push(d.params.args.map((a) => a.value ?? a.description).join(" "));
      else if (d.method === "Log.entryAdded" && d.params.entry.level === "error") problems.push(d.params.entry.text);
    };
    await Promise.all(["Runtime.enable", "Page.enable", "Log.enable"].map((m) => cdp(m)));
    return;
  }
  throw new Error("L'application ne s'est pas ouverte");
};

await connect();
/** Ferme tout ; renvoie le code de sortie. */
const close = async (error) => {
  if (error) console.error("ÉCHEC", error.message, problems.length ? `\nConsole :\n${problems.join("\n")}` : "");
  app.kill();
  server.closeAllConnections();
  server.close();
  await sleep(1200);
  try {
    fs.rmSync(tmp, { recursive: true, force: true, maxRetries: 5, retryDelay: 400 });
  } catch {
    console.warn(`Dossier temporaire à supprimer : ${tmp}`);
  }
  process.exit(error ? 1 : 0);
};
/** Configure Anthropic vers le faux fournisseur, par l'interface. */
const configure = async () => {
  await click("Paramètres");
  // Un autre onglet a pu rester ouvert.
  await click("Modèles IA");
  await type("Adresse de Anthropic", base);
  await key("Enter", 13);
  await type("Clé API Anthropic", "cle-de-test-e2e-123456");
  await key("Enter", 13);
  await has("Enregistrée");
};
const removeKey = async () => {
  await click("Paramètres");
  await click("Modèles IA");
  await click("Supprimer");
  await until("clé supprimée", `!!${find("Clé API Anthropic")}`);
  console.log("ok  la clé de test est retirée du coffre");
};
return { base, tmp, cdp, run, until, has, find, click, key, type, shot, equal, problems, close, configure, removeKey };
}
