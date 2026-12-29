// Passe la vraie application en anglais, parcourt les écrans et cherche tout texte resté en français.
// Usage : node tests/e2e/language.mjs <chemin de mochi.exe> <dossier des captures>
import fs from "node:fs";
import path from "node:path";
import { launch } from "./harness.mjs";

const [exe, shots] = process.argv.slice(2);
let script = [];
/** Mission en anglais : deux agents demandent un accord en même temps. */
const mission = (body) => {
  const who = /^You are (.+?), /.exec(body.system)?.[1];
  if (!["Manager", "Developer", "Designer"].includes(who)) return null;
  const last = JSON.stringify(body.messages.at(-1)), all = JSON.stringify(body.messages);
  const work = (id, name) => ({ calls: [["share_artifact", { name: name + ".md", kind: id === "T1" ? "design" : "report", content: "Ready." }], ["write_file", { path: name + ".txt", content: "ok" }], ["complete_task", { task: id, status: "done", result: "File written." }]] });
  if (who === "Manager") {
    if (last.includes("[Mission assigned by the user]")) return { calls: [["create_tasks", { tasks: [{ key: "a", assignee: "Designer", title: "First file", description: "Write it." }, { key: "b", assignee: "Developer", title: "Second file", description: "Write it." }] }]] };
    if (all.includes("[Task T1 completed]") && all.includes("[Task T2 completed]")) return { calls: [["finish_mission", { success: true, result: "Both files are ready." }]] };
  }
  if (last.includes("[Task T1 assigned by")) return work("T1", "first");
  if (last.includes("[Task T2 assigned by")) return work("T2", "second");
  return { text: "Waiting." };
};
const app = await launch(exe, shots, (body) => mission(body) ?? script.shift());
const { tmp, run, until, has, click, key, type, shot, equal, problems } = app;
const project = path.join(tmp, "project");
fs.mkdirSync(project);

/** Textes et libellés visibles à l'écran qui ressemblent à du français. */
const french = () => run(`(() => {
  const out = [document.body.innerText];
  for (const e of document.querySelectorAll("*")) for (const a of ["aria-label", "title", "placeholder"]) if (e.getAttribute(a)) out.push(e.getAttribute(a));
  const re = /[àâçéèêëîïôùûœÀÂÇÉÈÊ«»]|(^|[^\\p{L}])(le|les|des|une|dans|avec|pour|du|aucun|sur|par|vous|votre|autres?|attente|rapport|maquette)(?=$|[^\\p{L}])/iu;
  return out.join("\\n").split("\\n").filter((l) => re.test(l.replace("Français", "").replace("Langue / Language", ""))).join(" | ");
})()`);
const check = async (name) => {
  await shot(`en-${name}`);
  equal(await french(), "", `aucun français : ${name}`);
};
const choose = (value) => run(`(() => { const s = document.querySelector('select[aria-label="Langue / Language"]'); Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, "value").set.call(s, "${value}"); s.dispatchEvent(new Event("change", { bubbles: true })); })()`);

try {
  await has("Que faut-il faire ?");
  await app.configure();
  await click("Général");
  await choose("en");
  await until("interface en anglais", `document.documentElement.lang === "en"`);
  await has("Steps per task");
  await check("general");
  for (const [tab, text] of [["AI models", "Reasoning effort"], ["Plugins", "Commands and diagnostics"], ["API connectors", "No connectors."], ["MCP servers", "No MCP servers."], ["Memory", "No memories."]]) {
    await click(tab);
    await has(text);
    await check(tab.toLowerCase().replace(" ", "-"));
  }
  await click("Mochi Brain");
  await has("No model yet");
  await check("brain");
  await click("Training");
  await has("Unavailable");
  await check("brain-training");
  await click("Learning");
  await has("No reviews yet.");
  await check("learning");
  await click("Action log");
  await has("No actions yet.");
  await check("journal");

  await click("Team");
  await has("Software development");
  await check("team");
  await click("Create an agent");
  await has("System instructions");
  await check("agent");
  await click("Close");

  await click("New conversation");
  await has("What needs doing?");
  await check("welcome");
  script = [
    { calls: [["update_plan", { objective: "Demo", steps: [{ title: "Open the project", status: "in_progress" }] }], ["set_workspace", { path: project }]] },
    { calls: [["run_command", { command: "Write-Output hello" }]] },
    { text: "Finished." },
    { text: "Finished." },
  ];
  await type("Message for MOCHI", `Work in ${project}`);
  await key("Enter", 13);
  await has("MOCHI will be able to read the files in this folder.");
  await click("Allow");
  await has("Write-Output hello");
  await check("approval");
  await click("Allow");
  await has("Finished.");
  await has("Usage");
  await check("chat");

  await click("Team");
  await has("Software development");
  await run(`window.__TAURI_INTERNALS__.invoke("start_mission", { objective: "Create two files", workspace: ${JSON.stringify(project)}, limits: { max_tokens: 500000, max_minutes: 10, max_parallel: 4 } }).then(() => 1)`);
  const open = `[...document.querySelectorAll("li button")].find(b => b.innerText.startsWith("Create two files"))`;
  await until("mission dans la liste", `!!${open}`);
  await run(`${open}.click()`);
  await until("deux accords demandés", `document.querySelector("[role=alertdialog]") && /1 (more|autre)/.test(document.body.innerText)`);
  await check("mission-approval");
  await click("Shared space");
  await has("first.md");
  await check("mission-space");
  await click("Messages");
  await click("Allow");
  await until("second accord", `document.querySelectorAll("[role=alertdialog]").length === 1 && !/1 (more|autre)/.test(document.body.innerText)`);
  await click("Allow");
  await has("Both files are ready.");
  await until("mission terminée", `document.querySelector("header p")?.innerText === "Completed"`);
  await check("mission-result");

  await click("Settings");
  await click("General");
  await choose("fr");
  await until("retour au français", `document.documentElement.lang === "fr"`);
  await has("Étapes par tâche");
  await click("Équipe");
  await has("Développement logiciel");
  console.log("ok  retour au français, agents compris");
  await app.removeKey();
  equal(problems.length, 0, "aucune erreur dans la console");
  await app.close();
} catch (e) {
  await app.shot("en-echec").catch(() => {});
  await app.close(e);
}
