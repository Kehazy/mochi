import { Check, ExternalLink, LoaderCircle, Plus, Trash2 } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { AddKey } from "../components/AddKey";
import { ModelPicker } from "../components/ModelPicker";
import { Button, IconButton, Input, Row, Select, Switch } from "../components/ui";
import { Updates } from "../components/Updates";
import { useApp, type SettingsTab } from "../hooks/useApp";
import { api } from "../services/api";
import { BRAIN } from "../services/brain";
import type { Bootstrap, Connector, McpServer, McpTool, Memory, PluginInfo, Policy, ProviderInfo, Settings } from "../services/types";
import { tr } from "../services/i18n";

/** Champ enregistré quand on le quitte ou sur Entrée. */
function SavedInput({ value, onSave, ...props }: { value: string; onSave: (v: string) => void } & Omit<React.ComponentProps<typeof Input>, "value" | "onChange">) {
  const [draft, setDraft] = useState(value);
  useEffect(() => setDraft(value), [value]);
  return (
    <Input
      {...props}
      value={draft}
      onChange={(e) => setDraft(e.target.value)}
      onBlur={() => draft !== value && onSave(draft)}
      onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()}
    />
  );
}

function NumberInput({ name, label }: { name: "max_steps" | "context_tokens" | "ollama_num_ctx" | "command_timeout_secs"; label: string }) {
  const { boot, saveSettings } = useApp();
  return <SavedInput type="number" aria-label={label} value={String(boot!.settings[name])} onSave={(v) => void saveSettings({ [name]: Math.max(0, Math.round(Number(v))) } as Partial<Settings>)} />;
}

function SecretField({ name, label }: { name: string; label: string }) {
  const { boot, setSecret } = useApp();
  const [value, setValue] = useState("");
  const present = boot!.secrets[name];
  if (present) {
    return (
      <div className="flex w-full items-center gap-2">
        <span className="flex flex-1 items-center gap-2 text-ok"><Check size={16} /> {tr("Enregistrée", "Saved")}</span>
        <Button tone="danger" onClick={() => void setSecret(name, "")}>{tr("Supprimer", "Delete")}</Button>
      </div>
    );
  }
  return (
    <form
      className="flex w-full gap-2"
      onSubmit={async (e) => {
        e.preventDefault();
        if (value.trim() && (await setSecret(name, value))) setValue("");
      }}
    >
      <Input type="password" value={value} onChange={(e) => setValue(e.target.value)} placeholder={tr("Coller la clé", "Paste the key")} aria-label={label} />
      <Button type="submit" tone="primary" disabled={!value.trim()}>{tr("Enregistrer", "Save")}</Button>
    </form>
  );
}

function Provider({ info }: { info: ProviderInfo }) {
  const { boot, saveSettings, fail } = useApp();
  const { settings, secrets } = boot!;
  const active = settings.provider === info.id;
  const [test, setTest] = useState<{ state: "idle" | "busy" | "ok" | "error"; text: string }>({ state: "idle", text: "" });
  const ready = !info.needs_key || secrets[`provider:${info.id}`];
  useEffect(() => setTest({ state: "idle", text: "" }), [ready, settings.base_urls[info.id]]);
  const check = async () => {
    setTest({ state: "busy", text: "" });
    try {
      const n = (await api.listModels(info.id)).length;
      setTest({ state: "ok", text: tr(`Connexion réussie, ${n} modèle${n > 1 ? "s" : ""}.`, `Connected, ${n} model${n === 1 ? "" : "s"}.`) });
    } catch (e) {
      setTest({ state: "error", text: String(e) });
    }
  };
  return (
    <section className={`rounded-2xl border p-5 transition ${active ? "border-accent/60 bg-panel" : "border-line"}`}>
      <div className="flex items-center gap-3">
        <h3 className="flex-1 text-base font-semibold">{info.name}</h3>
        <button type="button" onClick={() => api.openLink(info.key_url).catch(fail)} className="flex items-center gap-1.5 text-[13px] text-muted hover:text-ink">
          {info.needs_key ? tr("Obtenir une clé", "Get a key") : tr("Installer Ollama", "Install Ollama")} <ExternalLink size={13} />
        </button>
        {active ? <span className="text-[13px] font-medium text-accent">{tr("Utilisé", "In use")}</span> : <Button className="h-8" onClick={() => void saveSettings({ provider: info.id })}>{tr("Utiliser", "Use")}</Button>}
      </div>
      <div className="mt-4 grid grid-cols-[6rem_minmax(0,1fr)] items-center gap-x-4 gap-y-3">
        {info.needs_key && (
          <>
            <span className="text-muted">{tr("Clé API", "API key")}</span>
            <SecretField name={`provider:${info.id}`} label={tr(`Clé API ${info.name}`, `${info.name} API key`)} />
          </>
        )}
        <span className="text-muted">{tr("Modèle", "Model")}</span>
        <ModelPicker provider={info.id} className="max-w-80 rounded-lg border border-line" />
        <span className="text-muted">{tr("Adresse", "Address")}</span>
        <SavedInput value={settings.base_urls[info.id] ?? ""} placeholder={info.base_url} aria-label={tr(`Adresse de ${info.name}`, `${info.name} address`)} onSave={(v) => void saveSettings({ base_urls: { ...settings.base_urls, [info.id]: v.trim() } })} />
      </div>
      <div className="mt-4 flex items-center gap-3">
        <Button disabled={!ready || test.state === "busy"} onClick={() => void check()}>
          {test.state === "busy" && <LoaderCircle size={15} className="animate-spin" />} {tr("Tester la connexion", "Test connection")}
        </Button>
        <span role="status" className={`selectable min-w-0 flex-1 text-[13px] ${test.state === "error" ? "text-danger" : "text-ok"}`}>{test.text}</span>
      </div>
    </section>
  );
}

const vaults: Record<Bootstrap["os"], [string, string]> = {
  Windows: ["le Gestionnaire d'identification Windows", "Windows Credential Manager"],
  macOS: ["le Trousseau de macOS", "the macOS Keychain"],
  Linux: ["le trousseau de votre bureau Linux", "your Linux desktop's keyring"],
};

function Models() {
  const { boot, saveSettings, show } = useApp();
  const vault = vaults[boot!.os];
  return (
    <>
      <p className="mb-5 max-w-prose text-muted">{tr(`Les clés sont gardées dans ${vault[0]}. Elles ne sont ni affichées ni transmises au modèle.`, `Keys are kept in ${vault[1]}. They are never displayed or sent to the model.`)}</p>
      <section className="mb-6 rounded-2xl border border-line bg-panel p-5">
        <h3 className="mb-3 text-base font-semibold">{tr("Ajouter une clé", "Add a key")}</h3>
        <AddKey />
      </section>
      <div className="space-y-4">{boot!.providers.filter((p) => p.id !== BRAIN).map((p) => <Provider key={p.id} info={p} />)}</div>
      <div className="mt-6">
        <Row title="Mochi Brain" hint={tr("Le modèle local de MOCHI se gère dans sa propre page.", "MOCHI's local model is managed on its own page.")}>
          <Button onClick={() => show("brain")}>{tr("Ouvrir", "Open")}</Button>
        </Row>
        <Row title={tr("Effort de réflexion", "Reasoning effort")} hint={tr("Plus d'effort : meilleurs résultats sur les tâches difficiles, mais plus lent et plus cher. Appliqué par Anthropic, OpenAI et OpenRouter, si le modèle le permet.", "More effort gives better results on hard tasks, but is slower and more expensive. Applied by Anthropic, OpenAI and OpenRouter when the model supports it.")}>
          <Select value={boot!.settings.effort} aria-label={tr("Effort de réflexion", "Reasoning effort")} onChange={(e) => void saveSettings({ effort: e.target.value as Settings["effort"] })}>
            <option value="auto">{tr("Réglage du modèle", "Model default")}</option>
            <option value="low">{tr("Faible", "Low")}</option>
            <option value="medium">{tr("Moyen", "Medium")}</option>
            <option value="high">{tr("Élevé", "High")}</option>
          </Select>
        </Row>
      </div>
    </>
  );
}

function Plugins() {
  const { boot, saveSettings } = useApp();
  const { settings } = boot!;
  /** Réglage enregistré, sinon celui que le moteur applique par défaut. */
  const current = (p: PluginInfo) => settings.plugins[p.id] ?? p.settings;
  const update = (p: PluginInfo, patch: { enabled?: boolean; policy?: Policy }) => void saveSettings({ plugins: { ...settings.plugins, [p.id]: { ...current(p), ...patch } } });
  return (
    <>
      <p className="mb-2 max-w-prose text-muted">{tr("Un plugin désactivé est invisible pour l'agent. Les actions critiques, comme supprimer un fichier ou lire un secret, demandent toujours votre accord.", "A disabled plugin is invisible to the agent. Critical actions, such as deleting a file or reading a secret, always require your approval.")}</p>
      {boot!.plugins.map((p) => {
        const s = current(p);
        return (
          <div key={p.id} className="border-b border-line py-5 last:border-0">
            <div className="flex items-start gap-4">
              <div className="min-w-0 flex-1">
                <h3 className="font-medium">{p.name}</h3>
                <p className="text-[13px] text-muted">{p.description}</p>
                <p className="mt-1.5 font-mono text-xs text-muted">{p.tools.join("  ")}</p>
              </div>
              {p.core ? (
                <span className="text-[13px] text-muted">{tr("Toujours actif", "Always on")}</span>
              ) : (
                <>
                  <Select className="max-w-52" value={s.policy} disabled={!s.enabled} aria-label={tr(`Confirmations de ${p.name}`, `Confirmations for ${p.name}`)} onChange={(e) => update(p, { policy: e.target.value as Policy })}>
                    <option value="strict">{tr("Demander pour tout", "Ask for everything")}</option>
                    <option value="standard">{tr("Demander si sensible", "Ask if sensitive")}</option>
                    <option value="auto">{tr("Automatique", "Automatic")}</option>
                  </Select>
                  <div className="pt-1.5"><Switch checked={s.enabled} label={tr(`Activer ${p.name}`, `Enable ${p.name}`)} onChange={(enabled) => update(p, { enabled })} /></div>
                </>
              )}
            </div>
            {p.id === "commands" && s.enabled && s.policy === "auto" && (
              <p className="mt-3 text-[13px] text-warn">{tr("En mode automatique, l'agent exécute des commandes avec vos droits d'utilisateur sans vous consulter. Réservez-le à un dossier que vous pouvez perdre.", "In automatic mode, the agent runs commands with your user permissions without asking you. Use it only for a folder you can afford to lose.")}</p>
            )}
            {p.id === "screen" && s.enabled && (
              <p className="mt-3 text-[13px] text-warn">{tr("MOCHI prend la souris et le clavier. Les captures des fenêtres autorisées sont envoyées à votre fournisseur d'IA : fermez ce que vous ne voulez pas montrer. Appuyez sur Ctrl+Alt+S pour tout arrêter.", "MOCHI takes the mouse and keyboard. Captures of the allowed windows are sent to your AI provider: close anything you do not want to show. Press Ctrl+Alt+S to stop everything.")}</p>
            )}
            {p.id === "web" && s.enabled && (
              <div className="mt-4 flex flex-wrap items-center gap-3">
                <Select className="max-w-60" value={settings.search_engine} aria-label={tr("Moteur de recherche", "Search engine")} onChange={(e) => void saveSettings({ search_engine: e.target.value as Settings["search_engine"] })}>
                  <option value="duckduckgo">{tr("DuckDuckGo, sans clé", "DuckDuckGo, no key")}</option>
                  <option value="brave">Brave Search API</option>
                  <option value="tavily">Tavily</option>
                </Select>
                {settings.search_engine !== "duckduckgo" && <div className="w-full max-w-sm"><SecretField key={settings.search_engine} name={`search:${settings.search_engine}`} label={tr("Clé du moteur de recherche", "Search engine key")} /></div>}
              </div>
            )}
          </div>
        );
      })}
    </>
  );
}

function Connectors() {
  const { boot, saveSettings } = useApp();
  const list = boot!.settings.connectors;
  const empty = { name: "", base_url: "", description: "", auth_header: "Authorization", auth_prefix: "Bearer " };
  const [draft, setDraft] = useState<Omit<Connector, "id"> | null>(null);
  const set = (k: keyof typeof empty) => (e: React.ChangeEvent<HTMLInputElement>) => setDraft((d) => d && { ...d, [k]: e.target.value });
  return (
    <>
      <p className="mb-5 max-w-prose text-muted">{tr("Déclarez une API pour que l'agent puisse l'appeler. Son secret est ajouté par MOCHI au moment de l'envoi, et seulement vers l'adresse indiquée.", "Declare an API so the agent can call it. MOCHI adds its secret when sending the request, and only to the address you give.")}</p>
      <div className="space-y-4">
        {list.map((c) => (
          <section key={c.id} className="rounded-2xl border border-line p-5">
            <div className="flex items-start gap-3">
              <div className="min-w-0 flex-1">
                <h3 className="font-semibold">{c.name}</h3>
                <p className="selectable truncate font-mono text-[13px] text-muted">{c.base_url}</p>
                {c.description && <p className="mt-1 text-muted">{c.description}</p>}
              </div>
              <IconButton label={tr(`Supprimer ${c.name}`, `Delete ${c.name}`)} onClick={() => void saveSettings({ connectors: list.filter((x) => x.id !== c.id) })}><Trash2 size={16} /></IconButton>
            </div>
            {c.auth_header && <div className="mt-4 max-w-md"><SecretField name={`connector:${c.id}`} label={tr(`Secret de ${c.name}`, `Secret for ${c.name}`)} /></div>}
          </section>
        ))}
        {!list.length && !draft && <p className="text-muted">{tr("Aucun connecteur.", "No connectors.")}</p>}
        {draft ? (
          <form
            className="grid grid-cols-2 gap-4 rounded-2xl border border-line bg-panel p-5"
            onSubmit={async (e) => {
              e.preventDefault();
              const c = { ...draft, id: crypto.randomUUID(), name: draft.name.trim(), base_url: draft.base_url.trim() };
              if (await saveSettings({ connectors: [...list, c] })) setDraft(null);
            }}
          >
            <label className="space-y-1.5"><span className="text-muted">{tr("Nom", "Name")}</span><Input autoFocus required value={draft.name} onChange={set("name")} /></label>
            <label className="space-y-1.5"><span className="text-muted">{tr("Adresse de base", "Base address")}</span><Input required value={draft.base_url} onChange={set("base_url")} placeholder="https://api.exemple.com/v1" /></label>
            <label className="col-span-2 space-y-1.5"><span className="text-muted">{tr("À quoi sert-elle ? L'agent lit cette description.", "What is it for? The agent reads this description.")}</span><Input value={draft.description} onChange={set("description")} /></label>
            <label className="space-y-1.5"><span className="text-muted">{tr("En-tête d'authentification, vide si aucun", "Authentication header, empty if none")}</span><Input value={draft.auth_header} onChange={set("auth_header")} /></label>
            <label className="space-y-1.5"><span className="text-muted">{tr("Préfixe de la valeur", "Value prefix")}</span><Input value={draft.auth_prefix} onChange={set("auth_prefix")} /></label>
            <div className="col-span-2 flex justify-end gap-2">
              <Button onClick={() => setDraft(null)}>{tr("Annuler", "Cancel")}</Button>
              <Button type="submit" tone="primary">{tr("Ajouter", "Add")}</Button>
            </div>
          </form>
        ) : (
          <Button onClick={() => setDraft(empty)}><Plus size={16} /> {tr("Ajouter un connecteur", "Add a connector")}</Button>
        )}
      </div>
    </>
  );
}

function McpCard({ server }: { server: McpServer }) {
  const { boot, saveSettings } = useApp();
  const list = boot!.settings.mcp_servers;
  const [test, setTest] = useState<{ busy: boolean; error: string; tools: McpTool[] | null }>({ busy: false, error: "", tools: null });
  const check = async () => {
    setTest({ busy: true, error: "", tools: null });
    try {
      setTest({ busy: false, error: "", tools: await api.testMcp(server.id) });
    } catch (e) {
      setTest({ busy: false, error: String(e), tools: null });
    }
  };
  return (
    <section className="rounded-2xl border border-line p-5">
      <div className="flex items-start gap-3">
        <div className="min-w-0 flex-1">
          <h3 className="font-semibold">{server.name}</h3>
          <p className="selectable break-all font-mono text-[13px] text-muted">{server.command || server.url}</p>
        </div>
        <Switch checked={server.enabled} label={tr(`Activer ${server.name}`, `Enable ${server.name}`)} onChange={(enabled) => void saveSettings({ mcp_servers: list.map((m) => (m.id === server.id ? { ...m, enabled } : m)) })} />
        <IconButton label={tr(`Supprimer ${server.name}`, `Delete ${server.name}`)} onClick={() => void saveSettings({ mcp_servers: list.filter((m) => m.id !== server.id) })}><Trash2 size={16} /></IconButton>
      </div>
      {(server.url || server.secret_env) && <div className="mt-4 max-w-md"><SecretField name={`mcp:${server.id}`} label={tr(`Secret de ${server.name}`, `Secret for ${server.name}`)} /></div>}
      <div className="mt-4 flex items-center gap-3">
        <Button disabled={test.busy || !server.enabled} onClick={() => void check()}>
          {test.busy && <LoaderCircle size={15} className="animate-spin" />} {tr("Tester le serveur", "Test server")}
        </Button>
        {test.tools && <span role="status" className="text-[13px] text-ok">{tr(`Connecté, ${test.tools.length} outil${test.tools.length > 1 ? "s" : ""}.`, `Connected, ${test.tools.length} tool${test.tools.length === 1 ? "" : "s"}.`)}</span>}
      </div>
      {test.error && <p role="status" className="selectable mt-3 whitespace-pre-wrap break-words text-[13px] text-danger">{test.error}</p>}
      {test.tools && test.tools.length > 0 && (
        <ul className="mt-3 max-h-60 space-y-1 overflow-y-auto text-[13px]">
          {test.tools.map((t) => (
            <li key={t.name} className="flex gap-3" title={t.description}>
              <span className="selectable min-w-0 flex-1 truncate font-mono">{t.name}</span>
              <span className={t.read_only ? "text-muted" : "text-warn"}>{t.read_only ? tr("lecture", "read") : tr("accord à chaque fois", "approval every time")}</span>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}

function Mcp() {
  const { boot, saveSettings } = useApp();
  const list = boot!.settings.mcp_servers;
  const [remote, setRemote] = useState(false);
  const empty = { name: "", command: "", url: "", secret_env: "" };
  const [draft, setDraft] = useState<typeof empty | null>(null);
  const set = (k: keyof typeof empty) => (e: React.ChangeEvent<HTMLInputElement>) => setDraft((d) => d && { ...d, [k]: e.target.value });
  return (
    <>
      <p className="mb-5 max-w-prose text-muted">{tr("Un serveur MCP donne de nouveaux outils à MOCHI : messagerie, agenda, notes… Tout ce qui peut envoyer ou modifier demande votre accord à chaque fois. N'ajoutez que des serveurs de confiance.", "An MCP server gives MOCHI new tools: messaging, calendar, notes… Anything that may send or change something asks for your approval every time. Only add servers you trust.")}</p>
      <div className="space-y-4">
        {list.map((m) => <McpCard key={m.id} server={m} />)}
        {!list.length && !draft && <p className="text-muted">{tr("Aucun serveur MCP.", "No MCP servers.")}</p>}
        {draft ? (
          <form
            className="grid grid-cols-2 gap-4 rounded-2xl border border-line bg-panel p-5"
            onSubmit={async (e) => {
              e.preventDefault();
              const target = remote ? { command: "", url: draft.url.trim(), secret_env: "" } : { command: draft.command.trim(), url: "", secret_env: draft.secret_env.trim() };
              if (await saveSettings({ mcp_servers: [...list, { id: crypto.randomUUID(), name: draft.name.trim(), enabled: true, ...target }] })) setDraft(null);
            }}
          >
            <label className="space-y-1.5"><span className="text-muted">{tr("Nom du serveur", "Server name")}</span><Input autoFocus required value={draft.name} onChange={set("name")} /></label>
            <label className="space-y-1.5">
              <span className="text-muted">{tr("Type", "Type")}</span>
              <Select value={remote ? "url" : "command"} onChange={(e) => setRemote(e.target.value === "url")}>
                <option value="command">{tr("Programme sur ce PC", "Program on this PC")}</option>
                <option value="url">{tr("Adresse web", "Web address")}</option>
              </Select>
            </label>
            {remote ? (
              <label className="col-span-2 space-y-1.5"><span className="text-muted">{tr("Adresse du serveur", "Server address")}</span><Input required value={draft.url} onChange={set("url")} placeholder="https://exemple.com/mcp" /></label>
            ) : (
              <>
                <label className="col-span-2 space-y-1.5"><span className="text-muted">{tr("Commande", "Command")}</span><Input required value={draft.command} onChange={set("command")} placeholder="npx -y nom-du-serveur" /></label>
                <label className="col-span-2 space-y-1.5"><span className="text-muted">{tr("Variable du secret, si la documentation du serveur en demande une", "Secret variable, if the server's documentation asks for one")}</span><Input value={draft.secret_env} onChange={set("secret_env")} placeholder="API_TOKEN" /></label>
                <p className="col-span-2 text-[13px] text-warn">{tr("Cette commande lance un programme avec vos droits d'utilisateur, dès qu'une tâche commence.", "This command runs a program with your user permissions, as soon as a task starts.")}</p>
              </>
            )}
            <div className="col-span-2 flex justify-end gap-2">
              <Button onClick={() => setDraft(null)}>{tr("Annuler", "Cancel")}</Button>
              <Button type="submit" tone="primary">{tr("Ajouter", "Add")}</Button>
            </div>
          </form>
        ) : (
          <Button onClick={() => setDraft(empty)}><Plus size={16} /> {tr("Ajouter un serveur MCP", "Add an MCP server")}</Button>
        )}
      </div>
    </>
  );
}

const kinds = { preference: tr("Préférence", "Preference"), fact: tr("Fait", "Fact"), project: tr("Projet", "Project"), correction: tr("Correction", "Correction"), lesson: tr("Leçon", "Lesson"), rule: tr("Consigne", "Rule") };

function MemoryTab() {
  const { boot, saveSettings, fail } = useApp();
  const [list, setList] = useState<Memory[] | null>(null);
  const [query, setQuery] = useState("");
  const [content, setContent] = useState("");
  const [kind, setKind] = useState("preference");
  const load = useCallback(() => void api.memories(query).then(setList, fail), [query, fail]);
  useEffect(load, [load]);
  const act = (p: Promise<unknown>) => p.catch(fail).finally(load);
  return (
    <>
      <Row title={tr("Mémoire à long terme", "Long-term memory")} hint={tr("Quand elle est active, vos souvenirs sont joints aux nouvelles demandes et l'agent peut en proposer d'autres.", "When it is on, your memories are attached to new requests and the agent can suggest more.")}>
        <Switch checked={boot!.settings.memory_enabled} label={tr("Mémoire à long terme", "Long-term memory")} onChange={(memory_enabled) => void saveSettings({ memory_enabled })} />
      </Row>
      <form
        className="mt-6 flex gap-2"
        onSubmit={(e) => {
          e.preventDefault();
          if (!content.trim()) return;
          void act(api.addMemory(kind, content).then(() => setContent("")));
        }}
      >
        <Select className="max-w-36" value={kind} aria-label={tr("Type de souvenir", "Type of memory")} onChange={(e) => setKind(e.target.value)}>
          <option value="preference">{tr("Préférence", "Preference")}</option>
          <option value="correction">{tr("Correction", "Correction")}</option>
          <option value="fact">{tr("Fait", "Fact")}</option>
        </Select>
        <Input value={content} onChange={(e) => setContent(e.target.value)} placeholder={tr("Par exemple : je préfère TypeScript", "For example: I prefer TypeScript")} aria-label={tr("Nouveau souvenir", "New memory")} />
        <Button type="submit" tone="primary" disabled={!content.trim()}>{tr("Ajouter", "Add")}</Button>
      </form>
      <Input className="mt-6 max-w-sm" value={query} onChange={(e) => setQuery(e.target.value)} placeholder={tr("Filtrer les souvenirs", "Filter memories")} aria-label={tr("Filtrer les souvenirs", "Filter memories")} />
      <ul className="mt-3 divide-y divide-line">
        {list?.map((m) => (
          <li key={m.id} className="flex items-center gap-3 py-2.5">
            <span className="w-24 shrink-0 text-[13px] text-muted" title={m.workspace ?? undefined}>{kinds[m.kind]}</span>
            <SavedInput value={m.content} aria-label={tr("Souvenir", "Memory")} className="border-transparent bg-transparent hover:border-line" onSave={(v) => void act(api.updateMemory(m.id, v))} />
            <IconButton label={tr("Supprimer ce souvenir", "Delete this memory")} onClick={() => void act(api.deleteMemory(m.id))}><Trash2 size={15} /></IconButton>
          </li>
        ))}
      </ul>
      {list && !list.length && <p className="mt-4 text-muted">{query ? tr("Aucun souvenir trouvé.", "No memories found.") : tr("Aucun souvenir.", "No memories.")}</p>}
    </>
  );
}

function General() {
  const { boot, saveSettings } = useApp();
  return (
    <>
      <Updates />
      <Row title="Langue / Language" hint={tr("S'applique à l'interface, aux agents et aux nouveaux messages. L'historique garde sa langue d'origine.", "Applies to the interface, the agents and new messages. History keeps its original language.")}>
        <Select value={boot!.settings.language} aria-label="Langue / Language" onChange={(e) => void saveSettings({ language: e.target.value as Settings["language"] })}>
          <option value="auto">{tr("Langue du système", "System language")}</option>
          <option value="fr">Français</option>
          <option value="en">English</option>
        </Select>
      </Row>
      <Row title={tr("Thème", "Theme")}>
        <Select value={boot!.settings.theme} aria-label={tr("Thème", "Theme")} onChange={(e) => void saveSettings({ theme: e.target.value as Settings["theme"] })}>
          <option value="dark">{tr("Sombre", "Dark")}</option>
          <option value="light">{tr("Clair", "Light")}</option>
        </Select>
      </Row>
      <Row title="Notifications" hint={tr("Quand MOCHI attend votre accord ou a terminé, si sa fenêtre n'est pas au premier plan.", "When MOCHI needs your approval or has finished, if its window is not in front.")}>
        <Switch checked={boot!.settings.notifications} label="Notifications" onChange={(notifications) => void saveSettings({ notifications })} />
      </Row>
      <Row title={tr("Étapes par tâche", "Steps per task")} hint={tr("Nombre maximal d'échanges avec le modèle avant une pause.", "Maximum number of exchanges with the model before a pause.")}><NumberInput name="max_steps" label={tr("Étapes par tâche", "Steps per task")} /></Row>
      <Row title={tr("Durée maximale d'une commande", "Maximum command duration")} hint={tr("En secondes. La commande et ses processus sont ensuite arrêtés.", "In seconds. The command and its processes are then stopped.")}><NumberInput name="command_timeout_secs" label={tr("Durée maximale d'une commande", "Maximum command duration")} /></Row>
      <Row title={tr("Taille de la conversation envoyée", "Size of the conversation sent")} hint={tr("En jetons, pour les modèles en ligne. Au-delà, les anciens résultats sont allégés. À réduire si votre modèle accepte moins.", "In tokens, for online models. Beyond this, old results are trimmed. Lower it if your model accepts less.")}><NumberInput name="context_tokens" label={tr("Taille de la conversation envoyée", "Size of the conversation sent")} /></Row>
      <Row title={tr("Contexte Ollama", "Ollama context")} hint={tr("En jetons. Une valeur élevée demande plus de mémoire vidéo.", "In tokens. A high value needs more video memory.")}><NumberInput name="ollama_num_ctx" label={tr("Contexte Ollama", "Ollama context")} /></Row>
    </>
  );
}

const tabs: { id: SettingsTab; name: string; view: () => React.ReactNode }[] = [
  { id: "models", name: tr("Modèles IA", "AI models"), view: () => <Models /> },
  { id: "plugins", name: "Plugins", view: () => <Plugins /> },
  { id: "connectors", name: tr("Connecteurs API", "API connectors"), view: () => <Connectors /> },
  { id: "mcp", name: tr("Serveurs MCP", "MCP servers"), view: () => <Mcp /> },
  { id: "memory", name: tr("Mémoire", "Memory"), view: () => <MemoryTab /> },
  { id: "general", name: tr("Général", "General"), view: () => <General /> },
];

export function SettingsPage() {
  const { tab, show } = useApp();
  return (
    <div className="h-full overflow-y-auto">
      <div className="mx-auto max-w-3xl px-8 py-10">
        <h1 className="text-2xl font-semibold tracking-tight">{tr("Paramètres", "Settings")}</h1>
        <div role="tablist" className="mb-7 mt-5 flex flex-wrap gap-x-6 border-b border-line">
          {tabs.map((t) => (
            <button
              key={t.id}
              type="button"
              role="tab"
              aria-selected={tab === t.id}
              onClick={() => show("settings", t.id)}
              className={`-mb-px border-b-2 pb-2.5 transition ${tab === t.id ? "border-accent font-medium" : "border-transparent text-muted hover:text-ink"}`}
            >
              {t.name}
            </button>
          ))}
        </div>
        <div role="tabpanel">{tabs.find((t) => t.id === tab)!.view()}</div>
      </div>
    </div>
  );
}
