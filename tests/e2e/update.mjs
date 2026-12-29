// Mises à jour : proposée au lancement, refusée si le fichier est faux, ancien, ou si une tâche tourne.
// Rien n'est installé : le faux installateur n'est qu'un texte. Même usage que run.mjs.
import { execSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { launch } from "./harness.mjs";

const [exe, shots] = process.argv.slice(2);
const dir = fs.mkdtempSync(path.join(os.tmpdir(), "mochi-maj-"));
const [key, file] = [path.join(dir, "essai.key"), path.join(dir, "setup.exe")];
execSync(`npx tauri signer generate --ci -w "${key}"`, { stdio: "ignore" });
fs.writeFileSync(file, "faux installateur");
/** Signe le fichier pour une version, avec la clé d'essai. */
const sign = (version) => {
  execSync(`npx tauri signer sign -f "${key}" --app-version ${version} "${file}"`, { stdio: "ignore", env: { ...process.env, TAURI_SIGNING_PRIVATE_KEY_PASSWORD: "" } });
  return fs.readFileSync(`${file}.sig`, "utf8");
};
const [good, old] = [sign("9.9.9"), sign("1.0.0")];

let manifest = { version: "9.9.9", signature: good };
let content = "contenu modifié en route";
let hang = false;
let checks = 0;
const app = await launch(exe, shots, () => (hang ? { hang: true, text: "Je travaille" } : { text: "Fin." }), {
  env: (base) => ({ MOCHI_UPDATE_URL: `${base}/latest.json`, MOCHI_UPDATE_KEY: fs.readFileSync(`${key}.pub`, "utf8") }),
  route: (url, base) => {
    if (url === "/latest.json" && ++checks) return JSON.stringify({ version: manifest.version, notes: "**Français**\n- Nouveauté\n\n**English**\n- New", platforms: { "windows-x86_64": { signature: manifest.signature, url: `${base}/setup.exe` } } });
    if (url === "/setup.exe") return content;
  },
});
const { run, until, has, click, type, key: press, shot, equal, problems } = app;
const refused = "n'est pas signé par MOCHI pour cette version";
const check = async () => {
  const before = checks;
  await click("Rechercher une mise à jour");
  await until("recherche finie", `!document.querySelector('[aria-label="Rechercher une mise à jour"]').disabled`);
  equal(checks, before + 1, "la recherche interroge le serveur");
};

try {
  await has("Version 9.9.9 disponible");
  console.log("ok  la mise à jour est proposée au lancement");
  await click("Version 9.9.9 disponible");
  await has("Nouveauté");
  equal(await run(`document.querySelector("main").innerText.includes("New")`), false, "les notes sont dans la langue affichée");
  await shot("50-mise-a-jour");
  await click("Installer et redémarrer");
  await has(refused);
  console.log("ok  un fichier modifié est refusé");
  await click("Fermer le message");
  await until("message fermé", `!document.body.innerText.includes(${JSON.stringify(refused)})`);

  // Une ancienne version, intacte et bien signée, présentée comme nouvelle.
  manifest = { version: "9.9.9", signature: old };
  content = fs.readFileSync(file, "utf8");
  await check();
  await click("Installer et redémarrer");
  await has(refused);
  console.log("ok  la signature d'une autre version est refusée");
  await click("Fermer le message");

  await app.configure();
  hang = true;
  await click("Nouvelle conversation");
  await type("Message pour MOCHI", "Travaille");
  await press("Enter", 13);
  await has("Je travaille");
  await click("Version 9.9.9 disponible");
  await click("Installer et redémarrer");
  await has("Attendez la fin des tâches");
  console.log("ok  pas de mise à jour pendant une tâche");
  await click("Fermer le message");

  manifest = { version: "0.0.1", signature: good };
  await check();
  await has("MOCHI est à jour.");
  equal(await run(`document.body.innerText.includes("9.9.9")`), false, "une version plus ancienne n'est pas proposée");
  await app.removeKey();
  equal(problems.join("\n"), "", "aucune erreur dans la console");
  fs.rmSync(dir, { recursive: true, force: true });
  await app.close();
} catch (e) {
  await shot("echec-maj").catch(() => {});
  await app.removeKey().catch(() => {});
  await app.close(e);
}
