// Page Mochi Brain, sans modèle puis avec un paquet incomplet : l'état réel s'affiche, rien n'est simulé.
// Même usage que run.mjs.
import fs from "node:fs";
import path from "node:path";
import { DatabaseSync } from "node:sqlite";
import { launch } from "./harness.mjs";

const [exe, shots] = process.argv.slice(2);
const app = await launch(exe, shots, () => ({ text: "Réponse d'Anthropic." }));
const { tmp, run, until, has, click, type, key, shot, equal, problems } = app;
const button = (name) => `[...document.querySelectorAll("main button")].find((b) => b.innerText.trim() === "${name}")`;
const invoke = (command, args = {}) => run(`window.__TAURI_INTERNALS__.invoke("${command}", ${JSON.stringify(args)}).then((v) => v ?? "fait", (e) => "refus : " + e)`);

try {
  await has("Que faut-il faire ?");
  await click("Mochi Brain");
  await has("Pas encore de modèle");
  await has("Aucun dans cette version de MOCHI");
  await shot("70-sans-modele");
  await click("Entraînement");
  await has("Indisponible : aucun moteur d'entraînement");
  equal(await run(`/\\d+ ?%/.test(document.querySelector("main").innerText)`), false, "aucune statistique inventée");
  await shot("71-entrainement");
  await click("Modèles");
  await has("Aucun modèle installé.");

  // Le choix de dossier est une fenêtre de Windows : le dossier est inscrit directement dans la base.
  const folder = path.join(tmp, "mochi-brain-1.0");
  fs.mkdirSync(folder);
  fs.writeFileSync(path.join(folder, "vocabulaire.json"), "{}");
  const files = [{ path: "vocabulaire.json", size: 2, sha256: "00" }, { path: "poids.gguf", size: 4_000_000_000, sha256: "00" }];
  fs.writeFileSync(path.join(folder, "mochi-brain.json"), JSON.stringify({ format_version: 1, name: "Mochi Brain", version: "1.0", runtime: "a-venir", context_length: 32768, tools: true, files }));
  const db = new DatabaseSync(path.join(tmp, "profil", "mochi.db"));
  db.prepare("INSERT INTO settings (key, value) VALUES ('mochi-brain', ?)").run(JSON.stringify({ folders: [folder], active: folder }));
  db.close();
  await has("Fichiers manquants : poids.gguf");
  await has("ne contient pas de moteur d'inférence pour « a-venir »");
  equal(await run(`${button("Charger")}.disabled`), true, "un modèle incompatible ne se charge pas");
  await shot("72-incomplet");
  equal((await invoke("brain_load")).startsWith("refus : Fichiers manquants"), true, "le moteur le refuse aussi");
  await click("Tableau de bord");
  await has("Chargement impossible");

  // Choisi quand même : la raison est claire, et revenir à un autre fournisseur suffit.
  await app.configure();
  const use = (provider) => run(`(async () => { const i = window.__TAURI_INTERNALS__.invoke; const b = await i("bootstrap"); await i("save_settings", { settings: { ...b.settings, provider: "${provider}", models: { ...b.settings.models, "mochi-brain": "Mochi Brain-1.0" } } }); location.reload(); return 1; })()`);
  const ask = async () => {
    await type("Message pour MOCHI", "Bonjour");
    await key("Enter", 13);
  };
  await use("mochi-brain");
  await has("Que faut-il faire ?");
  await ask();
  await has("Mochi Brain n'a pas pu être chargé");
  await use("anthropic");
  await has("Que faut-il faire ?");
  await ask();
  await has("Réponse d'Anthropic.");
  console.log("ok  les autres fournisseurs ne sont pas touchés");

  await click("Mochi Brain");
  await click("Modèles");
  await click("Retirer de la liste");
  await has("Aucun modèle installé.");
  equal(fs.existsSync(path.join(folder, "vocabulaire.json")), true, "retirer un modèle ne supprime rien");
  await app.removeKey();
  equal(problems.join("\n"), "", "aucune erreur dans la console");
  await app.close();
} catch (e) {
  await shot("echec-brain").catch(() => {});
  await app.removeKey().catch(() => {});
  await app.close(e);
}
