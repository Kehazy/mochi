// Contrôle de l'écran, pour de vrai : MOCHI regarde une petite application, y tape un message et clique.
// Prend la souris et le clavier pendant une minute environ. Même usage que run.mjs.
import { execFileSync, spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { launch, sleep } from "./harness.mjs";

const [exe, shots] = process.argv.slice(2);
const dir = fs.mkdtempSync(path.join(os.tmpdir(), "mochi-cible-"));
const [cible, journal] = [path.join(dir, "mochi-cible.exe"), path.join(dir, "recu.txt")];
execFileSync(path.join(process.env.SystemRoot, "Microsoft.NET/Framework64/v4.0.30319/csc.exe"), ["/nologo", "/target:winexe", "/codepage:65001", `/out:${cible}`, path.resolve("tests/e2e/cible.cs")]);
const target = spawn(cible, [journal], { stdio: "ignore" });
const received = () => (fs.existsSync(journal) ? fs.readFileSync(journal, "utf8") : "");

let script = [], last;
const app = await launch(exe, shots, (body) => {
  last = body;
  return script.shift()?.(body);
});
const { run, until, has, click, type, key, shot, equal, problems } = app;
/** Résultats d'outils reçus par le modèle au dernier tour. */
const results = () => last.messages.at(-1).content.filter((b) => b.type === "tool_result");
const flat = (r) => (typeof r.content === "string" ? r.content : r.content.filter((c) => c.type === "text").map((c) => c.text).join("\n"));
let id = 0;
const call = (name, input = {}) => () => ({ calls: [[`window_${name}`, { ...(name === "list" ? {} : { window: id }), ...input }]] });
const card = (text) => until(`demande « ${text} »`, `!!document.querySelector("[role=alertdialog]")?.innerText.includes(${JSON.stringify(text)})`);
const ask = async (text) => {
  await click("Nouvelle conversation");
  await type("Message pour MOCHI", text);
  await key("Enter", 13);
};

try {
  await has("Que faut-il faire ?");
  await app.configure();
  await click("Plugins");
  equal(await run(`document.querySelector('[role=switch][aria-label="Activer Contrôle de l\\'écran"]').getAttribute("aria-checked")`), "false", "désactivé par défaut");
  await click("Activer Contrôle de l'écran");
  // Même en automatique, chaque application se débloque par un accord.
  await run(`(() => { const s = document.querySelector('select[aria-label="Confirmations de Contrôle de l\\'écran"]'); Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, "value").set.call(s, "auto"); s.dispatchEvent(new Event("change", { bubbles: true })); })()`);
  await sleep(400);

  script = [
    call("list"),
    () => {
      const line = flat(results()[0]).split("\n").find((l) => l.includes("mochi-cible"));
      id = Number(line?.match(/-?\d+/)?.[0]);
      return call("look")();
    },
    call("click", { x: 200, y: 80 }),
    call("type", { text: "Bonjour Ana,\nj'arrive à 18 h 🙂" }),
    call("click", { x: 200, y: 150 }),
    call("type", { text: "mot-de-passe" }),
    call("click", { x: 110, y: 225 }),
    call("type", { text: "4242 4242 4242 4242" }),
    () => ({ text: "Message envoyé." }),
  ];
  await ask("Écris à Ana");
  await card("titres de vos fenêtres");
  await click("Autoriser pour la tâche");
  await card("mochi-cible : Cible MOCHI");
  equal(await run(`document.body.innerText.includes("Ctrl+Alt+S arrête tout")`), true, "l'accord nomme l'application et l'arrêt d'urgence");
  await shot("30-accord-application");
  await click("Autoriser pour la tâche");
  await card("j'arrive à 18 h");
  equal(await run(`document.querySelector("[role=alertdialog]").innerText.includes("Autoriser pour la tâche")`), false, "un texte ne s'autorise pas d'avance");
  await shot("31-texte");
  await click("Autoriser");
  await card("mot-de-passe");
  await click("Autoriser");
  await has("Message envoyé.");
  equal(received(), "Bonjour Ana,\nj'arrive à 18 h 🙂|\n", "le message est reçu tel quel, et le mot de passe n'a pas été tapé");
  const all = last.messages.flatMap((m) => m.content).filter((b) => b.type === "tool_result");
  equal(all.filter((b) => Array.isArray(b.content) && b.content.some((c) => c.type === "image")).length, 5, "le modèle reçoit une capture après chaque geste");
  equal(all.some((b) => flat(b).includes("mot de passe")) && flat(all.at(-1)).includes("carte bancaire"), true, "mot de passe et carte bancaire refusés");
  const picture = all.map((b) => Array.isArray(b.content) && b.content.find((c) => c.type === "image")).filter(Boolean).at(-1);
  fs.writeFileSync(path.join(shots, "32-vu-par-le-modele.png"), Buffer.from(picture.source.data, "base64"));

  // Arrêt d'urgence, au clavier, pendant que MOCHI travaille.
  script = [call("look"), () => ({ hang: true, text: "Je continue" })];
  await ask("Continue");
  await card("mochi-cible : Cible MOCHI");
  await click("Autoriser");
  await has("Je continue");
  execFileSync("powershell.exe", ["-NoProfile", "-Command", `Add-Type -Namespace W -Name K -MemberDefinition '[DllImport("user32.dll")] public static extern void keybd_event(byte k,byte s,int f,int e);'; foreach($k in 17,18,83){[W.K]::keybd_event($k,0,0,0)}; foreach($k in 83,18,17){[W.K]::keybd_event($k,0,2,0)}`]);
  await has("Tâche arrêtée.");
  console.log("ok  Ctrl+Alt+S arrête la tâche");
  await app.removeKey();
  equal(problems.join("\n"), "", "aucune erreur dans la console");
  target.kill();
  await app.close();
} catch (e) {
  await shot("echec-ecran").catch(() => {});
  target.kill();
  await app.removeKey().catch(() => {});
  await app.close(e);
}
