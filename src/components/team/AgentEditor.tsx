import { Copy, Trash2, X } from "lucide-react";
import { motion } from "motion/react";
import { useCallback, useEffect, useState } from "react";
import { useApp } from "../../hooks/useApp";
import { useTeam } from "../../hooks/useTeam";
import { BRAIN } from "../../services/brain";
import { api } from "../../services/api";
import type { Policy, Profile, Task, TeamMemory } from "../../services/types";
import { Mochi } from "../Mochi";
import { ModelPicker } from "../ModelPicker";
import { Button, IconButton, Input, Select, Switch, when } from "../ui";
import { taskText } from "./AgentCard";
import { tr } from "../../services/i18n";

export const blank: Profile = {
  id: "", name: "", avatar: "antenna", color: "#8fc7e8", specialty: "", description: "", personality: "", instructions: "",
  provider: "", model: "", tools: ["list_dir", "read_file", "search_files"], policy: "standard",
  personal_memory: true, shared_memory: true, enabled: true, manager: false,
};

const colors = ["#f4b0b2", "#f39a84", "#f0c673", "#a9d18e", "#8fd6c4", "#8fc7e8", "#a8b4f0", "#d9a5e8"];

const toolNames: Record<string, string> = {
  list_dir: tr("Lister un dossier", "List a folder"), read_file: tr("Lire un fichier", "Read a file"), search_files: tr("Chercher dans les fichiers", "Search in files"), write_file: tr("Écrire un fichier", "Write a file"),
  edit_file: tr("Modifier un fichier", "Edit a file"), move_file: tr("Déplacer un fichier", "Move a file"), delete_file: tr("Mettre à la corbeille", "Move to the recycle bin"), analyze_project: tr("Analyser un projet", "Analyze a project"),
  create_project: tr("Créer un projet", "Create a project"), project_tasks: tr("Tâches du projet", "Project tasks"), run_command: tr("Exécuter une commande", "Run a command"), diagnose: tr("Compiler, tester, lint", "Build, test, lint"),
  web_search: tr("Recherche web", "Web search"), fetch_url: tr("Lire une page web", "Read a web page"), http_request: tr("Appeler une API", "Call an API"),
  open_url: tr("Ouvrir un site", "Open a website"), open_app: tr("Ouvrir une application", "Open an application"),
  window_list: tr("Lister les fenêtres", "List windows"), window_look: tr("Regarder une fenêtre", "Look at a window"), window_click: tr("Cliquer", "Click"), window_scroll: tr("Faire défiler", "Scroll"), window_key: tr("Appuyer sur une touche", "Press a key"), window_type: tr("Taper un texte", "Type text"),
};

function Field({ label, hint, children }: { label: string; hint?: string; children: React.ReactNode }) {
  return (
    <label className="block">
      <span className="mb-1.5 block font-medium">{label}</span>
      {children}
      {hint && <span className="mt-1 block text-[13px] text-muted">{hint}</span>}
    </label>
  );
}

function Option({ label, hint, checked, onChange }: { label: string; hint: string; checked: boolean; onChange: (v: boolean) => void }) {
  return (
    <div className="flex items-center justify-between gap-4">
      <span>
        <span className="block font-medium">{label}</span>
        <span className="text-[13px] text-muted">{hint}</span>
      </span>
      <Switch checked={checked} label={label} onChange={onChange} />
    </div>
  );
}

function History({ agent }: { agent: Profile }) {
  const fail = useApp((s) => s.fail);
  const [data, setData] = useState<{ memories: TeamMemory[]; tasks: Task[] } | null>(null);
  const [text, setText] = useState("");
  const load = useCallback(() => void api.agentHistory(agent.id).then(setData, fail), [agent.id, fail]);
  useEffect(load, [load]);
  return (
    <>
      <section>
        <h3 className="mb-2 font-semibold">{tr("Mémoire personnelle", "Personal memory")}</h3>
        <form
          className="flex gap-2"
          onSubmit={(e) => {
            e.preventDefault();
            if (text.trim()) void api.addTeamMemory(agent.id, text).then(() => setText(""), fail).finally(load);
          }}
        >
          <Input value={text} onChange={(e) => setText(e.target.value)} placeholder={tr("Ce que cet agent doit retenir", "What this agent should remember")} aria-label={tr("Nouveau souvenir de l'agent", "New memory for the agent")} />
          <Button type="submit" disabled={!text.trim()}>{tr("Ajouter", "Add")}</Button>
        </form>
        <ul className="mt-2 divide-y divide-line">
          {data?.memories.map((m) => (
            <li key={m.id} className="flex items-start gap-2 py-2">
              <span className="selectable min-w-0 flex-1 break-words">{m.content}</span>
              <IconButton label={tr("Supprimer ce souvenir", "Delete this memory")} className="size-7" onClick={() => void api.deleteTeamMemory(m.id).catch(fail).finally(load)}>
                <Trash2 size={14} />
              </IconButton>
            </li>
          ))}
        </ul>
        {data && !data.memories.length && <p className="mt-2 text-[13px] text-muted">{tr("Aucun souvenir. L'agent en ajoute au fil des missions.", "No memories. The agent adds some as missions go by.")}</p>}
      </section>
      <section>
        <h3 className="mb-2 font-semibold">{tr("Historique de missions", "Mission history")}</h3>
        <ul className="divide-y divide-line">
          {data?.tasks.map((t) => (
            <li key={t.mission_id + t.id} className="flex gap-3 py-2 text-[13.5px]">
              <span className="min-w-0 flex-1 truncate" title={t.result}>{t.title}</span>
              <span className={t.status === "done" ? "text-ok" : t.status === "failed" ? "text-danger" : "text-muted"}>{taskText[t.status]}</span>
              <span className="tabular-nums text-muted">{t.started_at && when(t.started_at)}</span>
            </li>
          ))}
        </ul>
        {data && !data.tasks.length && <p className="text-[13px] text-muted">{tr("Aucune tâche pour le moment.", "No tasks yet.")}</p>}
      </section>
    </>
  );
}

export function AgentEditor({ agent }: { agent: Profile }) {
  const { boot } = useApp();
  const { avatars, tools, edit, refresh, attempt } = useTeam();
  const [p, setP] = useState(agent);
  const [confirm, setConfirm] = useState(false);
  const [busy, setBusy] = useState(false);
  const set = <K extends keyof Profile>(k: K, v: Profile[K]) => setP((x) => ({ ...x, [k]: v }));
  const changed = JSON.stringify(p) !== JSON.stringify(agent);
  const isNew = !agent.id;
  /** Exécute, puis ouvre l'agent renvoyé ou ferme le panneau. */
  const run = async (f: () => Promise<Profile | null>) => {
    setBusy(true);
    const ok = await attempt(async () => {
      const next = await f();
      await refresh();
      edit(next);
    });
    if (!ok) setBusy(false);
  };
  const groups = boot!.plugins.map((g) => ({ ...g, tools: g.tools.filter((t) => tools.includes(t)) })).filter((g) => g.tools.length);
  const keyless = p.provider && boot!.providers.find((i) => i.id === p.provider)?.needs_key && !boot!.secrets[`provider:${p.provider}`];

  return (
    <motion.aside
      aria-label={isNew ? tr("Créer un agent", "Create an agent") : tr(`Modifier ${agent.name}`, `Edit ${agent.name}`)}
      initial={{ x: 40, opacity: 0 }}
      animate={{ x: 0, opacity: 1 }}
      transition={{ duration: 0.2, ease: [0.2, 0.8, 0.2, 1] }}
      className="absolute inset-y-0 right-0 z-40 flex w-full max-w-xl flex-col border-l border-line bg-panel shadow-2xl"
      onKeyDown={(e) => e.key === "Escape" && !changed && edit(null)}
    >
      <header className="flex items-center gap-4 border-b border-line px-6 py-4">
        <Mochi size={52} color={p.color} avatar={p.avatar} />
        <h2 className="min-w-0 flex-1 truncate text-lg font-semibold">{p.name || tr("Nouvel agent", "New agent")}</h2>
        {!isNew && !agent.manager && <Switch checked={p.enabled} label={tr("Agent actif", "Agent enabled")} onChange={(v) => set("enabled", v)} />}
        <IconButton label={tr("Fermer", "Close")} onClick={() => edit(null)}><X size={18} /></IconButton>
      </header>

      <div className="min-h-0 flex-1 overflow-y-auto px-6 py-6">
        <form
          id="agent-form"
          className="space-y-6"
          onSubmit={(e) => {
            e.preventDefault();
            void run(async () => {
              await api.saveAgent(p);
              return null;
            });
          }}
        >
          <Field label={tr("Nom", "Name")} hint={tr("Les agents s'écrivent en utilisant ce nom.", "Agents write to each other using this name.")}>
            <Input autoFocus={isNew} required maxLength={30} value={p.name} onChange={(e) => set("name", e.target.value)} />
          </Field>
          <div>
            <span className="mb-2 block font-medium">Avatar</span>
            <div className="flex flex-wrap gap-2">
              {avatars.map((a) => (
                <button key={a} type="button" aria-label={`Avatar ${a}`} aria-pressed={p.avatar === a} onClick={() => set("avatar", a)} className={`grid size-14 place-items-center rounded-xl border transition ${p.avatar === a ? "border-accent bg-raised" : "border-line hover:border-muted/60"}`}>
                  <Mochi size={34} color={p.color} avatar={a} />
                </button>
              ))}
            </div>
          </div>
          <div>
            <span className="mb-2 block font-medium">{tr("Couleur", "Color")}</span>
            <div className="flex flex-wrap items-center gap-2">
              {colors.map((c) => (
                <button key={c} type="button" aria-label={tr(`Couleur ${c}`, `Color ${c}`)} aria-pressed={p.color === c} onClick={() => set("color", c)} className={`size-8 rounded-full border-2 transition ${p.color === c ? "border-ink" : "border-transparent"}`} style={{ background: c }} />
              ))}
              <input type="color" aria-label={tr("Autre couleur", "Another color")} value={p.color} onChange={(e) => set("color", e.target.value)} className="h-8 w-10 cursor-pointer rounded-lg border border-line bg-transparent" />
            </div>
          </div>
          <Field label={tr("Rôle", "Role")} hint={tr("Le Manager s'en sert pour répartir le travail.", "The Manager uses it to distribute the work.")}>
            <Input required value={p.specialty} onChange={(e) => set("specialty", e.target.value)} placeholder={tr("Traduction et relecture", "Translation and proofreading")} />
          </Field>
          <Field label="Description"><Input value={p.description} onChange={(e) => set("description", e.target.value)} /></Field>
          <Field label={tr("Personnalité", "Personality")}><Input value={p.personality} onChange={(e) => set("personality", e.target.value)} placeholder={tr("Précis, bienveillant", "Precise, kind")} /></Field>
          <Field label={tr("Instructions système", "System instructions")}>
            <textarea rows={6} value={p.instructions} onChange={(e) => set("instructions", e.target.value)} className="w-full resize-y rounded-lg border border-line bg-bg px-3 py-2 focus:border-accent focus:outline-none" />
          </Field>

          <div className="grid grid-cols-2 gap-4">
            <Field label={tr("Fournisseur IA", "AI provider")}>
              <Select value={p.provider} onChange={(e) => setP((x) => ({ ...x, provider: e.target.value, model: "" }))}>
                <option value="">{tr("Réglage général", "General setting")}</option>
                {boot!.providers.map((i) => <option key={i.id} value={i.id}>{i.name}</option>)}
              </Select>
            </Field>
            <div>
              <span className="mb-1.5 block font-medium">{tr("Modèle", "Model")}</span>
              {p.provider ? (
                <ModelPicker provider={p.provider} value={p.model} onChoose={(id) => set("model", id)} className="rounded-lg border border-line" />
              ) : (
                <p className="flex h-9 items-center truncate text-muted">{boot!.settings.models[boot!.settings.provider] || tr("Aucun modèle choisi", "No model selected")}</p>
              )}
            </div>
          </div>
          {p.provider === BRAIN && <p className="text-[13px] text-muted">{tr("Chargez le modèle dans la page Mochi Brain avant une mission, sinon l'agent en sera absent.", "Load the model on the Mochi Brain page before a mission, otherwise the agent will be absent from it.")}</p>}
          {keyless && <p className="text-[13px] text-warn">{tr("Aucune clé pour ce fournisseur : l'agent sera absent des missions tant qu'elle n'est pas ajoutée dans Paramètres.", "No key for this provider: the agent will be absent from missions until one is added in Settings.")}</p>}

          <fieldset>
            <legend className="mb-2 font-medium">{tr("Outils autorisés", "Allowed tools")}</legend>
            <div className="space-y-3">
              {groups.map((g) => (
                <div key={g.id}>
                  <p className="mb-1 text-[13px] text-muted">{g.name}{!g.settings.enabled && tr(", désactivé dans les paramètres", ", disabled in settings")}</p>
                  <div className="grid grid-cols-2 gap-x-4 gap-y-1">
                    {g.tools.map((t) => (
                      <label key={t} className="flex cursor-pointer items-center gap-2.5 py-0.5">
                        <input type="checkbox" className="size-4 accent-(--accent)" checked={p.tools.includes(t)} onChange={(e) => set("tools", e.target.checked ? [...p.tools, t] : p.tools.filter((x) => x !== t))} />
                        <span>{toolNames[t] ?? t}</span>
                      </label>
                    ))}
                  </div>
                </div>
              ))}
              {boot!.settings.mcp_servers.length > 0 && (
                <div>
                  <p className="mb-1 text-[13px] text-muted">{tr("Serveurs MCP", "MCP servers")}</p>
                  <div className="grid grid-cols-2 gap-x-4 gap-y-1">
                    {boot!.settings.mcp_servers.map((m) => {
                      const key = `mcp:${m.id}`;
                      return (
                        <label key={key} className="flex cursor-pointer items-center gap-2.5 py-0.5">
                          <input type="checkbox" className="size-4 accent-(--accent)" checked={p.tools.includes(key)} onChange={(e) => set("tools", e.target.checked ? [...p.tools, key] : p.tools.filter((x) => x !== key))} />
                          <span className="min-w-0 truncate">{m.name}{!m.enabled && tr(", désactivé", ", disabled")}</span>
                        </label>
                      );
                    })}
                  </div>
                </div>
              )}
            </div>
          </fieldset>
          <Field
            label="Permissions"
            hint={p.policy === "auto" ? tr("Cet agent écrit des fichiers et lance des commandes sans vous consulter. Les actions critiques demandent toujours votre accord.", "This agent writes files and runs commands without asking you. Critical actions always require your approval.") : tr("Les actions critiques demandent toujours votre accord.", "Critical actions always require your approval.")}
          >
            <Select value={p.policy} onChange={(e) => set("policy", e.target.value as Policy)}>
              <option value="strict">{tr("Demander pour tout", "Ask for everything")}</option>
              <option value="standard">{tr("Demander si sensible", "Ask if sensitive")}</option>
              <option value="auto">{tr("Automatique", "Automatic")}</option>
            </Select>
          </Field>
          <Option label={tr("Accès à la mémoire personnelle", "Access to personal memory")} hint={tr("Son expérience, visible par lui seul.", "Its own experience, visible only to itself.")} checked={p.personal_memory} onChange={(v) => set("personal_memory", v)} />
          <Option label={tr("Accès à la mémoire partagée", "Access to shared memory")} hint={tr("Informations communes et missions passées.", "Common information and past missions.")} checked={p.shared_memory} onChange={(v) => set("shared_memory", v)} />
        </form>
        {!isNew && <div className="mt-8 space-y-7 border-t border-line pt-7"><History agent={agent} /></div>}
      </div>

      <footer className="flex items-center gap-2 border-t border-line px-6 py-4">
        {confirm ? (
          <>
            <span className="flex-1">{tr(`Supprimer ${agent.name} et sa mémoire ?`, `Delete ${agent.name} and its memory?`)}</span>
            <Button onClick={() => setConfirm(false)}>{tr("Garder", "Keep")}</Button>
            <Button tone="danger" disabled={busy} onClick={() => void run(async () => { await api.deleteAgent(agent.id); return null; })}>{tr("Supprimer l'agent", "Delete agent")}</Button>
          </>
        ) : (
          <>
            {!isNew && <Button disabled={busy || changed} onClick={() => void run(() => api.duplicateAgent(agent.id))}><Copy size={15} /> {tr("Dupliquer", "Duplicate")}</Button>}
            {!isNew && !agent.manager && <Button tone="danger" onClick={() => setConfirm(true)}>{tr("Supprimer", "Delete")}</Button>}
            <Button type="submit" form="agent-form" tone="primary" className="ml-auto" disabled={busy || (!isNew && !changed)}>{isNew ? tr("Créer l'agent", "Create agent") : tr("Enregistrer", "Save")}</Button>
          </>
        )}
      </footer>
    </motion.aside>
  );
}
