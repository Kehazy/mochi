// Construit l'installateur à publier et, avec la clé de signature, ce qu'il faut pour la mise à jour automatique.
// Résultat dans release/ : l'installateur et latest.json, à joindre tous les deux à la version sur GitHub.
//
// La clé privée reste hors du dépôt : ~/.tauri/mochi.key, ou TAURI_SIGNING_PRIVATE_KEY.
// Perdue, les versions déjà installées ne pourraient plus se mettre à jour.
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

// Rust inscrit le chemin des sources dans l'exécutable : le dossier personnel, donc le nom d'utilisateur Windows,
// est remplacé par un chemin neutre.
const env = { ...process.env, RUSTFLAGS: [process.env.RUSTFLAGS, `--remap-path-prefix=${os.homedir()}=C:\\build`].filter(Boolean).join(" ") };
const key = path.join(os.homedir(), ".tauri", "mochi.key");
if (!env.TAURI_SIGNING_PRIVATE_KEY && fs.existsSync(key)) Object.assign(env, { TAURI_SIGNING_PRIVATE_KEY: key, TAURI_SIGNING_PRIVATE_KEY_PASSWORD: "" });
const signed = !!env.TAURI_SIGNING_PRIVATE_KEY;

// Le moteur de Mochi Brain : préparé ici, car il pèse trop lourd pour le dépôt.
if (!fs.existsSync("src-tauri/llama/llama-server.exe")) {
  const { status } = spawnSync("node scripts/llama.mjs", { shell: true, stdio: "inherit" });
  if (status !== 0) process.exit(status ?? 1);
}
const extra = path.join(fs.mkdtempSync(path.join(os.tmpdir(), "mochi-release-")), "publication.json");
fs.writeFileSync(extra, JSON.stringify({ bundle: { resources: { "llama/*": "llama/" }, ...(signed ? { createUpdaterArtifacts: true } : {}) } }));
const command = `npx tauri build --config "${extra}"`;
const { status } = spawnSync(command, { shell: true, stdio: "inherit", env });
if (status !== 0) process.exit(status ?? 1);

const { version } = JSON.parse(fs.readFileSync("package.json", "utf8"));
const setup = `MOCHI_${version}_x64-setup.exe`;
const built = path.join(env.CARGO_TARGET_DIR ?? "src-tauri/target", "release/bundle/nsis", setup);
fs.mkdirSync("release", { recursive: true });
fs.copyFileSync(built, path.join("release", setup));
if (!signed) {
  console.warn("Sans clé de signature : pas de latest.json, cette version ne sera pas proposée en mise à jour.");
  process.exit(0);
}
const notes = `release/notes-${version}.md`;
fs.writeFileSync(
  "release/latest.json",
  JSON.stringify(
    {
      version,
      notes: fs.existsSync(notes) ? fs.readFileSync(notes, "utf8") : "",
      pub_date: new Date().toISOString(),
      platforms: {
        "windows-x86_64": { signature: fs.readFileSync(`${built}.sig`, "utf8"), url: `https://github.com/Kehazy/mochi/releases/download/v${version}/${setup}` },
      },
    },
    null,
    2,
  ),
);
console.log(`Prêt dans release/ : ${setup} et latest.json`);
