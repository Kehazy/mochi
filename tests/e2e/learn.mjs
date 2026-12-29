// Apprentissage : bilan, propositions à valider, correction, document étudié. Même usage que run.mjs.
import fs from "node:fs";
import path from "node:path";
import { launch } from "./harness.mjs";

const [exe, shots] = process.argv.slice(2);
const review = JSON.stringify({
  went_well: ["La question a reçu une réponse."],
  went_wrong: ["Un fichier a été lu avant de choisir un dossier."],
  lessons: [{ problem: "Une lecture échoue sans dossier de travail.", solution: "demander le dossier d'abord.", project: false }],
  improvement: { reason: "La lecture a échoué.", rule: "Vérifier le dossier de travail avant de lire." },
});
let script = [];
let last;
const app = await launch(exe, shots, (body) => {
  last = JSON.stringify(body.messages.at(-1));
  return script.shift();
}, { review });
const { tmp, run, until, has, click, type, key, shot, equal, problems } = app;
const project = path.join(tmp, "projet");
fs.mkdirSync(project);
fs.writeFileSync(path.join(project, "contrat.txt"), "Garantie\n\nLes réparations sont gratuites pendant trois ans.");
const ask = async (text) => {
  await type("Message pour MOCHI", text);
  await key("Enter", 13);
};

try {
  await has("Que faut-il faire ?");
  await app.configure();
  await click("Nouvelle conversation");
  script = [{ calls: [["read_file", { path: "notes.txt" }]] }, { text: "Salut client, voilà ta réponse." }];
  await ask("Réponds au client");
  await has("Salut client");
  await has("2 à valider");
  console.log("ok  un bilan propose, sans rien appliquer");

  // Correction écrite par l'utilisateur.
  await click("Corriger MOCHI");
  await type("Correction à retenir", "Toujours vouvoyer les clients.");
  await shot("60-correction");
  script = [{ text: "Bonjour, voici votre réponse." }];
  await click("Retenir et refaire");
  await has("voici votre réponse");
  equal(last.includes("(correction) Toujours vouvoyer") && last.includes("Refais-le"), true, "la correction est retenue et appliquée");
  equal(last.includes("dossier d'abord"), false, "une leçon non validée ne sert pas");

  await click("Apprentissage");
  // Le texte proposé est modifiable : il est dans un champ.
  await until("consigne proposée", `[...document.querySelectorAll("textarea")].some((t) => t.value === "Vérifier le dossier de travail avant de lire.")`);
  await has("Un fichier a été lu avant");
  await shot("61-apprentissage");
  await click("Retenir");
  await has("1 à valider");
  await click("Refuser");
  await has("Aucune proposition.");
  equal(await run(`document.querySelector("nav").innerText.includes("à valider")`), false, "tout est validé ou refusé");

  // Document étudié avec un accord, puis consulté.
  await click("Nouvelle conversation");
  script = [
    { calls: [["set_workspace", { path: project }]] },
    { calls: [["study_document", { path: "contrat.txt" }]] },
    { calls: [["search_knowledge", { query: "durée réparation" }]] },
    { text: "Trois ans, d'après contrat.txt." },
  ];
  await ask(`Étudie le contrat dans ${project}`);
  await click("Autoriser");
  await until("accord d'étude", `document.querySelector("[role=alertdialog]")?.innerText.includes("prochaines conversations")`);
  await shot("62-document");
  await click("Autoriser");
  await has("Trois ans, d'après");
  equal(last.includes("gratuites pendant trois ans"), true, "le passage utile est retrouvé");
  await click("Apprentissage");
  await click("Oublier contrat.txt");
  await has("Aucun document.");
  console.log("ok  un document s'oublie");

  await app.removeKey();
  equal(problems.join("\n"), "", "aucune erreur dans la console");
  await app.close();
} catch (e) {
  await shot("echec-apprentissage").catch(() => {});
  await app.removeKey().catch(() => {});
  await app.close(e);
}
