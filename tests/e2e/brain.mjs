// Mochi Brain est un modèle parmi les autres : on le choisit dans la discussion, sans clé et sans page à part.
// Même usage que run.mjs.
import fs from "node:fs";
import path from "node:path";
import { DatabaseSync } from "node:sqlite";
import { launch } from "./harness.mjs";

const [exe, shots] = process.argv.slice(2);
// Un faux programme suffit pour que MOCHI croie avoir son moteur : le vrai n'est pas dans le dépôt.
const engine = fs.mkdtempSync(path.join(process.env.TEMP, "mochi-moteur-"));
fs.writeFileSync(path.join(engine, "llama-server.exe"), "pas un programme");
const app = await launch(exe, shots, () => ({ text: "Réponse d'Anthropic." }), { env: () => ({ MOCHI_LLAMA_DIR: engine }) });
const { tmp, run, until, has, click, type, key, shot, equal, problems } = app;
const text = (s) => run(`document.body.innerText.includes(${JSON.stringify(s)})`);
const list = () => run(`document.querySelector('[aria-haspopup="listbox"]').click()`);
const option = async (name) => {
  await until(`modèle « ${name} »`, `[...document.querySelectorAll('[role=option]')].some((o) => o.innerText.includes(${JSON.stringify(name)}))`);
  await run(`[...document.querySelectorAll('[role=option]')].find((o) => o.innerText.includes(${JSON.stringify(name)})).click()`);
};
const ask = async (message) => {
  await type("Message pour MOCHI", message);
  await key("Enter", 13);
};

try {
  await has("Que faut-il faire ?");
  equal(await run(`document.querySelector("nav").innerText.includes("Mochi Brain")`), false, "pas de section Mochi Brain");
  await has("Sans clé, choisissez Mochi Brain");
  await list();
  await has("Mochi Brain, sur ce PC et sans clé");
  await has("Ajouter un modèle de ce PC");
  await shot("70-liste-sans-cle");
  await key("Escape", 27);

  // Le choix de dossier est une fenêtre de Windows : les dossiers sont inscrits directement dans la base.
  const make = (version, size) => {
    const folder = path.join(tmp, `mochi-brain-${version}`);
    fs.mkdirSync(folder);
    fs.writeFileSync(path.join(folder, "poids.gguf"), "{}");
    const files = [{ path: "poids.gguf", size, sha256: "44136fa355b3678a1146ad16f7e8649e94fb4fc21fe77e8310c060f61caaff8a" }];
    fs.writeFileSync(path.join(folder, "mochi-brain.json"), JSON.stringify({ format_version: 1, name: "Mochi Brain", version, runtime: "llama.cpp", context_length: 32768, tools: true, license: "Licence d'essai", files }));
    return folder;
  };
  const [good, broken] = [make("1.0", 2), make("2.0", 4_000_000_000)];
  const db = new DatabaseSync(path.join(tmp, "profil", "mochi.db"));
  db.prepare("INSERT INTO settings (key, value) VALUES ('mochi-brain', ?)").run(JSON.stringify({ folders: [good, broken], active: good }));
  db.close();

  await list();
  await until("le modèle installé", `document.body.innerText.includes("Mochi Brain-1.0")`);
  equal(await text("Mochi Brain-2.0"), false, "un modèle incomplet n'est pas proposé");
  await shot("71-liste");
  await option("Mochi Brain-1.0");
  await until("l'accueil sans demande de clé", `!document.body.innerText.includes("Pour commencer, collez")`);
  console.log("ok  utilisable sans aucune clé");

  // Le faux moteur ne démarre pas : la discussion dit pourquoi.
  await ask("Bonjour");
  await has("Mochi Brain n'a pas pu être chargé");
  await shot("72-echec");

  await click("Paramètres");
  await click("Modèles IA");
  await has("Mochi Brain, sur ce PC");
  await has("Fichier incomplet");
  await has("Licence d'essai");
  await run(`[...document.querySelectorAll("h3")].find((h) => h.innerText.startsWith("Mochi Brain, sur ce PC")).scrollIntoView()`);
  await shot("73-parametres");
  await click("Retirer Mochi Brain-2.0");
  await until("retiré", `!document.body.innerText.includes("Mochi Brain-2.0")`);
  equal(fs.existsSync(path.join(broken, "poids.gguf")), true, "retirer un modèle ne supprime rien");

  // Revenir à un autre fournisseur se fait au même endroit.
  await app.configure();
  await click("Nouvelle conversation");
  await list();
  await option("Claude Opus 5.6");
  await ask("Bonjour");
  await has("Réponse d'Anthropic.");
  console.log("ok  retour à un autre fournisseur depuis la même liste");
  await app.removeKey();
  equal(problems.join("\n"), "", "aucune erreur dans la console");
  fs.rmSync(engine, { recursive: true, force: true });
  await app.close();
} catch (e) {
  await shot("echec-brain").catch(() => {});
  await app.removeKey().catch(() => {});
  await app.close(e);
}
