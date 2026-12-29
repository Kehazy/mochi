// Premier lancement sans clé Anthropic : une clé OpenAI collée suffit, puis les modèles de deux clés se mélangent.
// Même usage que run.mjs.
import { launch } from "./harness.mjs";

const [exe, shots] = process.argv.slice(2);
const app = await launch(exe, shots, () => ({ text: "Fin." }));
const { run, until, has, click, type, key, shot, equal, problems, base } = app;
const address = async (name, url) => {
  await type(`Adresse de ${name}`, url);
  await key("Enter", 13);
  await until(`adresse de ${name}`, `document.querySelector('input[aria-label="Adresse de ${name}"]').value === ${JSON.stringify(url)}`);
};
const forget = () => run(`Promise.all(["openai", "xai"].map((p) => window.__TAURI_INTERNALS__.invoke("set_secret", { name: "provider:" + p, value: "" }))).then(() => 1)`);

try {
  await has("collez la clé de votre fournisseur");
  await shot("40-sans-cle");
  // Les deux fournisseurs sont remplacés par le faux serveur local.
  await click("Paramètres");
  await address("OpenAI", `${base}/v1`);
  await address("xAI", `${base}/v1`);
  await click("Nouvelle conversation");

  await type("Votre clé API", "AIzaSy-inconnue-123456");
  await key("Enter", 13);
  await has("Clé non reconnue");
  await run(`document.querySelector('input[aria-label="Votre clé API"]').select()`);
  await app.cdp("Input.insertText", { text: "sk-proj-cle-de-test-e2e" });
  await key("Enter", 13);
  await has("Choisissez un dossier, décrivez le résultat voulu.");
  await until("Anthropic n'est plus demandé", `!document.body.innerText.includes("Anthropic")`);
  console.log("ok  aucune clé Anthropic n'est demandée");
  await shot("41-cle-openai");

  await click("Paramètres");
  await type("Votre clé API", "xai-cle-de-test-e2e-123456");
  await key("Enter", 13);
  await until("xAI utilisé", `[...document.querySelectorAll("section")].some((s) => s.querySelector("h3")?.innerText === "xAI" && s.innerText.includes("Utilisé"))`);
  await click("Nouvelle conversation");
  await until("sélecteur", `!!document.querySelector('main button[aria-haspopup="listbox"]')`);
  await run(`document.querySelector('main button[aria-haspopup="listbox"]').click()`);
  await until("modèles des deux clés", `["OpenAI", "xAI"].every((n) => document.querySelectorAll('[role=group][aria-label="' + n + '"] [role=option]').length === 2)`);
  console.log("ok  les modèles des deux clés sont proposés");
  await shot("42-modeles-de-toutes-les-cles");
  await run(`document.querySelector('[role=group][aria-label="OpenAI"] [role=option]:last-child').click()`);
  await click("Paramètres");
  await until("OpenAI utilisé", `[...document.querySelectorAll("section")].some((s) => s.querySelector("h3")?.innerText === "OpenAI" && s.innerText.includes("Utilisé"))`);
  console.log("ok  choisir un modèle change de fournisseur");
  await forget();
  equal(problems.join("\n"), "", "aucune erreur dans la console");
  await app.close();
} catch (e) {
  await shot("echec-cles").catch(() => {});
  await forget().catch(() => {});
  await app.close(e);
}
