// Mission d'équipe dans la vraie application : cinq agents, tâches parallèles, échanges directs,
// panne et réattribution, confirmations, création d'un agent. Même usage que run.mjs.
import fs from "node:fs";
import path from "node:path";
import { launch } from "./harness.mjs";

const [exe, shots] = process.argv.slice(2);
const task = (key, assignee, title, description, depends_on = []) => ({ key, assignee, title, description, depends_on });
const done = (t, result) => ["complete_task", { task: t, status: "done", result }];
const tell = (to, content, kind = "message") => ["team_send", { to: [to], content, kind }];
const page = (color) => `<!doctype html>\n<html lang="fr">\n  <body style="color: ${color}">\n    <h1>Horloge</h1>\n    <script src="horloge.js"></script>\n  </body>\n</html>\n`;

// Répond selon l'agent et ce qu'il vient de recevoir.
const reply = (body) => {
  const who = /^Tu es (.+?), membre/.exec(body.system)?.[1];
  const last = JSON.stringify(body.messages.at(-1)), all = JSON.stringify(body.messages);
  const got = (s) => last.includes(s);
  if (all.includes("Range les notes") || all.includes("Trier les notes")) {
    if (who === "Manager") {
      if (got("Mission confiée")) return { calls: [["create_tasks", { tasks: [task("tri", "Analyst", "Trier les notes", "Trie les notes par date.")] }]] };
      if (got("[Tâche T1 terminée]")) return { calls: [["finish_mission", { success: true, result: "Les notes sont rangées." }]] };
      return { text: "J'attends." };
    }
    // Bloqué jusqu'à la reprise.
    return got("avait été interrompue") ? { calls: [done("T1", "Notes triées.")] } : { hang: true, text: "Je trie" };
  }
  if (who === "Manager") {
    if (got("Mission confiée")) return { text: "Je répartis le travail.", delay: 500, calls: [["create_tasks", { tasks: [
      task("recherche", "Research", "Choisir le format d'heure", "Compare les formats d'heure et recommande-en un, avec la raison."),
      task("maquette", "Designer", "Concevoir l'horloge", "Publie une maquette : structure, couleurs, contraste."),
      task("code", "Developer", "Développer l'horloge", "Écris horloge.js et index.html selon la maquette, puis fais-les tester par Tester.", ["recherche", "maquette"]),
      task("securite", "Security", "Relire la sécurité", "Vérifie que la page n'expose rien de risqué.", ["code"]),
    ] }]] };
    if (got("en échec")) return { text: "Research est indisponible, je confie la tâche à Analyst.", calls: [["update_task", { task: "T1", action: "reassign", assignee: "Analyst", instructions: "Réponds en deux phrases." }]] };
    if (all.includes("[Tâche T4 terminée]")) return { calls: [["finish_mission", { success: true, result: "L'horloge est prête et testée.\n\n- `index.html` et `horloge.js` sont dans le dossier\n- **Tester** a trouvé un défaut de contraste, corrigé par **Developer**\n- **Security** n'a relevé aucun risque\n\nResearch étant en panne, **Analyst** a repris sa tâche." }]] };
    return { text: "J'attends les résultats." };
  }
  if (who === "Research") return { delay: 700, calls: [["complete_task", { task: "T1", status: "failed", result: "Mes sources sont inaccessibles." }]] };
  if (who === "Analyst" && got("[Tâche T1")) return { delay: 700, calls: [["team_remember", { scope: "shared", content: "Les horloges de l'équipe utilisent le format 24 heures" }], done("T1", "Format 24 heures : c'est l'usage en français et il évite toute ambiguïté.")] };
  if (who === "Designer" && got("[Tâche T2")) return { text: "Je prépare la maquette de l'horloge.", delay: 900, calls: [["share_artifact", { name: "maquette.md", kind: "design", content: "# Horloge\n\nTexte centré, grand format.\n\n| Élément | Couleur |\n| --- | --- |\n| Texte | `#222222` |\n| Fond | blanc |\n" }], done("T2", "Maquette publiée : maquette.md")] };
  if (who === "Developer") {
    if (got("[Tâche T3")) return { calls: [["read_artifact", { name: "maquette.md" }], ["write_file", { path: "index.html", content: page("#dddddd") }], ["write_file", { path: "horloge.js", content: "document.querySelector(\"h1\").textContent = new Date().toLocaleTimeString(\"fr-FR\");\n" }], tell("Tester", "L'horloge est prête dans index.html. Peux-tu vérifier l'affichage et le contraste ?", "handoff")] };
    if (got("contraste")) return { calls: [["read_file", { path: "index.html" }], ["edit_file", { path: "index.html", old_text: "#dddddd", new_text: "#222222" }], tell("Tester", "Corrigé : le texte utilise maintenant `#222222`, comme dans la maquette.")] };
    if (got("Validé")) return { calls: [done("T3", "index.html et horloge.js écrits, validés par Tester après correction du contraste.")] };
  }
  if (who === "Tester") {
    if (got("[Message de Developer")) return { delay: 500, calls: [["read_file", { path: "index.html" }]] };
    if (got("#dddddd")) return { calls: [tell("Developer", "Un défaut : le contraste est insuffisant.\n\n- **Attendu** : `#222222` selon la maquette\n- **Obtenu** : `#dddddd` sur fond blanc\n- **Fichier** : `index.html`, ligne 3", "result")] };
    if (got("#222222")) return { calls: [tell("Developer", "Validé, rien d'autre à signaler.", "result")] };
  }
  if (who === "Security" && got("[Tâche T4")) return { calls: [["read_file", { path: "horloge.js" }], done("T4", "Aucun risque : pas d'entrée utilisateur ni de requête externe, et `textContent` évite l'injection.")] };
  return { text: "J'attends une réponse." };
};

const app = await launch(exe, shots, reply);
const { tmp, cdp, run, until, has, click, key, type, shot, equal, problems } = app;
try {
  await has("Que faut-il faire ?");
  await app.configure();
  await click("Équipe");
  await has("Coordination de l'équipe");
  equal(await run(`document.querySelectorAll('section[aria-label="Agents"] > button').length`), 7, "sept agents affichés");
  await shot("20-equipe");

  await click("Créer un agent");
  await run(`document.querySelector("#agent-form input").focus()`);
  await cdp("Input.insertText", { text: "Traducteur" });
  await click("Avatar leaf");
  await click("Couleur #a8b4f0");
  await run(`document.querySelector('#agent-form input[placeholder="Traduction et relecture"]').focus()`);
  await cdp("Input.insertText", { text: "Traduction et relecture" });
  await shot("21-createur");
  await click("Créer l'agent");
  await until("agent créé", `document.querySelectorAll('section[aria-label="Agents"] > button').length === 8`);
  console.log("ok  agent créé");
  await click("Traducteur, Traduction");
  await click("Dupliquer");
  await has("Traducteur 2");
  await click("Supprimer");
  await click("Supprimer l'agent");
  await until("copie supprimée", `document.querySelectorAll('section[aria-label="Agents"] > button').length === 8 && !document.querySelector("#agent-form")`);
  console.log("ok  agent dupliqué puis supprimé");

  const project = path.join(tmp, "horloge");
  fs.mkdirSync(project);
  await type("Objectif de la mission", "Crée une page web qui affiche l'heure, claire et accessible.");
  // Le sélecteur de dossier est une fenêtre de Windows : le lancement passe ici par la même commande, avec le dossier.
  const id = await run(`(async () => (await window.__TAURI_INTERNALS__.invoke("start_mission", { objective: document.querySelector('textarea[aria-label="Objectif de la mission"]').value, workspace: ${JSON.stringify(project)}, limits: { max_tokens: 500000, max_minutes: 10, max_parallel: 4 } })).id)()`);
  equal(typeof id, "string", "mission lancée");
  await until("mission dans la liste", `[...document.querySelectorAll("li button")].some(b => b.innerText.startsWith("Crée une page web"))`);
  await run(`[...document.querySelectorAll("li button")].find(b => b.innerText.startsWith("Crée une page web")).click()`);
  await has("Concevoir l'horloge");
  await until("agents en parallèle", `[...document.querySelectorAll("[role=status]")].length >= 2`);
  await shot("22-parallele");
  console.log("ok  au moins deux agents travaillent en même temps");

  await has("demande votre accord");
  await has("Mémoriser : Les horloges de l'équipe");
  await click("Autoriser");
  await has("Un nouveau fichier sera créé.");
  equal(fs.existsSync(path.join(project, "index.html")), false, "aucun fichier avant l'accord");
  await shot("23-accord");
  await click("Autoriser pour la tâche");
  await has("le contraste est insuffisant");
  await until("mission terminée", `document.querySelector("header p")?.innerText === "Terminée"`, 30000);
  await has("L'horloge est prête et testée.");
  await shot("24-echanges");
  equal(fs.readFileSync(path.join(project, "index.html"), "utf8").includes("#222222"), true, "le défaut trouvé par Tester est corrigé");
  await click("Workflow");
  await has("Tâches et dépendances");
  await shot("25-workflow");
  await click("Espace partagé");
  await click("index.html");
  await has("#222222");
  await shot("26-espace");
  await click("Actions");
  await has("Écrire index.html");
  await click("Retour à l'équipe");
  await has("Les horloges de l'équipe utilisent le format 24 heures");
  await shot("27-tableau");

  // Une mission arrêtée reprend là où elle en était.
  await run(`window.__TAURI_INTERNALS__.invoke("start_mission", { objective: "Range les notes", workspace: null, limits: { max_tokens: 500000, max_minutes: 10, max_parallel: 4 } }).then(() => 1)`);
  await until("seconde mission", `[...document.querySelectorAll("li button")].some(b => b.innerText.startsWith("Range les notes"))`);
  await run(`[...document.querySelectorAll("li button")].find(b => b.innerText.startsWith("Range les notes")).click()`);
  await has("Je trie");
  await click("Arrêter la mission");
  await until("mission arrêtée", `document.querySelector("header p")?.innerText === "Arrêtée"`);
  await has("interrompue");
  await shot("28-arretee");
  await click("Reprendre la mission");
  await has("Les notes sont rangées.");
  equal(await run(`[...document.querySelectorAll("button")].some(b => b.innerText.includes("Reprendre la mission"))`), false, "la mission arrêtée a repris et s'est terminée");
  await shot("29-reprise");
  await click("Retour à l'équipe");

  await cdp("Page.reload");
  await until("rechargement", `!!${app.find("Équipe")}`);
  await click("Équipe");
  await has("Traducteur");
  await run(`[...document.querySelectorAll("li button")].find(b => b.innerText.startsWith("Crée une page web")).click()`);
  await has("L'horloge est prête et testée.");
  console.log("ok  mission et agents conservés");
  equal(await run(`document.querySelector("nav").innerText.includes("Aucune") || !document.querySelector("nav").innerText.includes("Crée une page")`), true, "les missions ne se mélangent pas aux conversations");
  await app.removeKey();
  equal(problems.join("\n"), "", "aucune erreur dans la console");
  await app.close();
} catch (e) {
  await shot("echec-equipe").catch(() => {});
  await app.close(e);
}
