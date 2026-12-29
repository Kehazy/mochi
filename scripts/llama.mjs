// Prépare llama.cpp pour l'installateur Windows, dans src-tauri/llama (hors du dépôt).
// Usage : node scripts/llama.mjs [archive déjà téléchargée]
// L'archive vient de la version officielle, et son empreinte est vérifiée avant toute extraction.
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

const version = "b13800";
const sha256 = "cecb2f90529c985f5b77e02c87a3a676648b4389340748d8db9008f9fba46b12";
const release = "https://github.com/ggml-org/llama.cpp/releases/download";
const out = "src-tauri/llama";
// Le serveur et ses bibliothèques, sans les autres programmes ni le calcul à distance (ggml-rpc).
const wanted = /^(llama-server\.exe|llama-server-impl\.dll|llama-common\.dll|llama\.dll|mtmd\.dll|ggml(-base|-vulkan|-cpu-\w+)?\.dll|libomp\.dll|LICENSE-LLVM-OpenMP)$/;

let archive = process.argv[2];
if (!archive) {
  console.log(`Téléchargement de llama.cpp ${version}`);
  const res = await fetch(`${release}/${version}/llama-${version}-bin-win-vulkan-x64.zip`);
  if (!res.ok) throw new Error(`Téléchargement impossible : ${res.status}`);
  archive = path.join(fs.mkdtempSync(path.join(os.tmpdir(), "mochi-llama-")), "llama.zip");
  fs.writeFileSync(archive, Buffer.from(await res.arrayBuffer()));
}
const found = createHash("sha256").update(fs.readFileSync(archive)).digest("hex");
if (found !== sha256) throw new Error(`Empreinte inattendue, archive refusée : ${found}`);

const temp = fs.mkdtempSync(path.join(os.tmpdir(), "mochi-llama-"));
// Le tar de Windows lit les archives zip.
execFileSync(path.join(process.env.SystemRoot, "System32/tar.exe"), ["-xf", path.resolve(archive), "-C", temp]);
const files = fs.readdirSync(temp, { recursive: true, withFileTypes: true }).filter((f) => f.isFile() && wanted.test(f.name));
if (!files.some((f) => f.name === "llama-server.exe") || !files.some((f) => f.name === "ggml-vulkan.dll")) throw new Error("Archive incomplète");
fs.rmSync(out, { recursive: true, force: true });
fs.mkdirSync(out, { recursive: true });
for (const f of files) fs.copyFileSync(path.join(f.parentPath, f.name), path.join(out, f.name));
fs.copyFileSync("docs/licences/llama.cpp.txt", path.join(out, "LICENSE-llama.cpp.txt"));
fs.rmSync(temp, { recursive: true, force: true });
console.log(`llama.cpp ${version} : ${files.length + 1} fichiers dans ${out}`);
