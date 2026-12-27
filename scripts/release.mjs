// Construit l'installateur à publier. Rust inscrit le chemin des sources dans l'exécutable :
// le dossier personnel, donc le nom d'utilisateur Windows, est remplacé par un chemin neutre.
import { spawnSync } from "node:child_process";
import os from "node:os";

const flags = [process.env.RUSTFLAGS, `--remap-path-prefix=${os.homedir()}=C:\\build`].filter(Boolean).join(" ");
const { status } = spawnSync("npx tauri build", { shell: true, stdio: "inherit", env: { ...process.env, RUSTFLAGS: flags } });
process.exit(status ?? 1);
