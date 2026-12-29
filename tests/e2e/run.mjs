// Pilote la vraie application MOCHI (WebView2) face à un faux fournisseur IA local.
// Usage : npx tauri build --debug --no-bundle --config tests/e2e/tauri.e2e.json
//         node tests/e2e/run.mjs <chemin de mochi.exe> <dossier des captures>
// Le profil est temporaire et séparé de celui de l'application installée.
import fs from "node:fs";
import path from "node:path";
import { launch } from "./harness.mjs";

const [exe, shots] = process.argv.slice(2);
let script = [];
let sent;
const app = await launch(exe, shots, (body) => ((sent = body), script.shift()));
const { tmp, cdp, run, until, has, click, key, type, shot, equal, problems } = app;
const project = path.join(tmp, "calculatrice");
fs.mkdirSync(project);
fs.writeFileSync(path.join(project, "package.json"), '{"name":"calculatrice","type":"module","scripts":{"test":"node --test"}}\n');
fs.writeFileSync(path.join(project, "calc.js"), "export function add(a, b) {\n  return a - b;\n}\n");
fs.writeFileSync(path.join(project, "calc.test.js"), 'import assert from "node:assert";\nimport test from "node:test";\nimport { add } from "./calc.js";\n\ntest("add", () => assert.equal(add(2, 3), 5));\n');

const plan = (...st) => ["update_plan", { objective: "Trouver et corriger le bug de la calculatrice", steps: ["Examiner le projet", "Corriger le calcul", "Lancer les tests"].map((title, i) => ({ title, status: st[i], priority: i === 1 ? "high" : "normal" })) }];
script = [
  { text: "Je commence par ouvrir le projet.", calls: [plan("in_progress", "pending", "pending"), ["set_workspace", { path: project }]] },
  { calls: [["analyze_project", {}], ["read_file", { path: "calc.js" }], ["diagnose", { kind: "test" }]] },
  { text: "`add` soustrait au lieu d'additionner. Je corrige.", calls: [plan("done", "in_progress", "pending"), ["edit_file", { path: "calc.js", old_text: "a - b", new_text: "a + b" }]] },
  { calls: [plan("done", "done", "in_progress"), ["diagnose", { kind: "test" }]] },
  { calls: [plan("done", "done", "done")] },
  { text: "Le bug est corrigé et le test passe.\n\n## Changement\n\nDans `calc.js`, `add` soustrayait ses arguments :\n\n```js\nexport function add(a, b) {\n  return a + b;\n}\n```\n\n| Vérification | Résultat |\n| --- | --- |\n| Test `add` | réussi |\n" },
  { hang: true, text: "Je réfléchis à la suite" },
];

try {
  await has("Que faut-il faire ?");
  await shot("01-accueil");
  await app.configure();
  await click("Tester la connexion");
  await has("Connexion réussie, 2 modèles.");
  equal(await run(`document.documentElement.innerHTML.includes("cle-de-test-e2e")`), false, "la clé n'est plus dans l'interface");
  await shot("02-modeles");

  await click("Nouvelle conversation");
  await type("Message pour MOCHI", "/");
  await has("Chercher et corriger les bugs");
  await shot("03-raccourcis");
  await key("Escape", 27);
  await type("Message pour MOCHI", `Analyse mon projet ${project} et corrige les bugs.`);
  await key("Enter", 13);

  await has("MOCHI pourra lire les fichiers de ce dossier.");
  await click("Autoriser");
  await has("npm run --silent test");
  await shot("04-commande");
  await click("Autoriser pour la tâche");
  await has("Le fichier existant sera modifié.");
  equal(fs.readFileSync(path.join(project, "calc.js"), "utf8").includes("a - b"), true, "rien n'est écrit avant l'accord");
  await shot("05-modification");
  await click("Autoriser");
  await has("Le bug est corrigé et le test passe.");
  await has("Consommation");
  await shot("06-rapport");
  equal(fs.readFileSync(path.join(project, "calc.js"), "utf8"), "export function add(a, b) {\n  return a + b;\n}\n", "le fichier est corrigé");
  equal(await run(`document.querySelector("aside").innerText.includes("code 0")`), true, "le test a réussi (code 0)");
  equal(await run(`document.querySelector("aside").innerText.includes("3 sur 3")`), true, "le plan est terminé");

  // Colle une capture de 2000 × 1000 pixels, comme après Impr. écran.
  await run(`(async () => {
    const c = document.createElement("canvas"); c.width = 2000; c.height = 1000;
    const g = c.getContext("2d"); g.fillStyle = "#c33"; g.fillRect(0, 0, 2000, 1000);
    const blob = await new Promise((r) => c.toBlob(r, "image/png"));
    const data = new DataTransfer(); data.items.add(new File([blob], "capture.png", { type: "image/png" }));
    document.querySelector("textarea").dispatchEvent(new ClipboardEvent("paste", { clipboardData: data, bubbles: true, cancelable: true }));
  })()`);
  await until("image jointe", `!!document.querySelector('img[alt="Image jointe 1"]')`);
  await shot("06b-image");
  await type("Message pour MOCHI", "Et ensuite ?");
  await key("Enter", 13);
  await has("Je réfléchis à la suite");
  const picture = sent.messages.at(-1).content.find((b) => b.type === "image")?.source;
  const png = Buffer.from(picture.data, "base64");
  equal(`${picture.media_type} ${png.readUInt32BE(16)}x${png.readUInt32BE(20)}`, "image/png 1568x784", "l'image collée part réduite");
  equal(await run(`!!document.querySelector('img[alt="Image envoyée"]') && !document.querySelector('img[alt="Image jointe 1"]')`), true, "l'image s'affiche dans le message envoyé");
  const t = Date.now();
  await click("Arrêter la tâche");
  await has("Tâche arrêtée.");
  equal(Date.now() - t < 2000, true, "arrêt immédiat");
  await shot("07-arret");

  await cdp("Page.reload");
  await has("Aujourd'hui");
  await run(`[...document.querySelectorAll("nav button")].find(b => b.innerText.startsWith("Analyse mon projet")).click()`);
  await has("Le bug est corrigé et le test passe.");
  console.log("ok  la conversation est conservée");
  await click("Journal des actions");
  await has("Modifier calc.js");
  await shot("08-journal");

  await click("Paramètres");
  for (const [tab, text, file] of [["Plugins", "Commandes et diagnostics", "09-plugins"], ["Connecteurs API", "Aucun connecteur.", "10-connecteurs"], ["Serveurs MCP", "Aucun serveur MCP.", "10b-mcp"], ["Mémoire", "Aucun souvenir.", "11-memoire"], ["Général", "Notifications Windows", "12-general"]]) {
    await click(tab);
    await has(text);
    await shot(file);
  }
  await click("Serveurs MCP");
  await click("Ajouter un serveur MCP");
  await cdp("Input.insertText", { text: "Messagerie" });
  await run(`document.querySelector('input[placeholder="npx -y nom-du-serveur"]').focus()`);
  await cdp("Input.insertText", { text: `node "${path.resolve("tests/common/serveur-mcp.mjs")}" nouveau` });
  await click("Ajouter");
  await click("Tester le serveur");
  await has("Connecté, 2 outils.");
  await has("accord à chaque fois");
  await shot("10c-mcp-teste");
  await click("Supprimer Messagerie");
  await has("Aucun serveur MCP.");
  console.log("ok  serveur MCP : ajout, test et suppression");
  await click("Mémoire");
  await type("Nouveau souvenir", "Je préfère TypeScript");
  await key("Enter", 13);
  await until("souvenir ajouté", `[...document.querySelectorAll('input[aria-label="Souvenir"]')].some(i => i.value === "Je préfère TypeScript")`);
  await click("Supprimer ce souvenir");
  await has("Aucun souvenir.");
  console.log("ok  mémoire : ajout et suppression");
  await click("Général");
  await run(`(() => { const s = document.querySelector('select[aria-label="Thème"]'); Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, "value").set.call(s, "light"); s.dispatchEvent(new Event("change", { bubbles: true })); })()`);
  await until("thème clair", `document.documentElement.dataset.theme === "light"`);
  await run(`[...document.querySelectorAll("nav button")].find(b => b.innerText.startsWith("Analyse mon projet")).click()`);
  await has("Le bug est corrigé et le test passe.");
  await cdp("Emulation.setDeviceMetricsOverride", { width: 860, height: 640, deviceScaleFactor: 1, mobile: false });
  await shot("13-clair-etroit");
  await cdp("Emulation.clearDeviceMetricsOverride");

  await app.removeKey();
  equal(problems.join("\n"), "", "aucune erreur dans la console");
  await app.close();
} catch (e) {
  await shot("echec").catch(() => {});
  await app.close(e);
}
