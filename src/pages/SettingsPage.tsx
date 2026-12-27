import { Check, ExternalLink, LoaderCircle, Plus, Trash2 } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { ModelPicker } from "../components/ModelPicker";
import { Button, IconButton, Input, Row, Select, Switch } from "../components/ui";
import { useApp, type SettingsTab } from "../hooks/useApp";
import { api } from "../services/api";
import type { Connector, Memory, Policy, ProviderInfo, Settings } from "../services/types";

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
        <span className="flex flex-1 items-center gap-2 text-ok"><Check size={16} /> Enregistrée</span>
        <Button tone="danger" onClick={() => void setSecret(name, "")}>Supprimer</Button>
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
      <Input type="password" value={value} onChange={(e) => setValue(e.target.value)} placeholder="Coller la clé" aria-label={label} />
      <Button type="submit" tone="primary" disabled={!value.trim()}>Enregistrer</Button>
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
      setTest({ state: "ok", text: `Connexion réussie, ${n} modèle${n > 1 ? "s" : ""}.` });
    } catch (e) {
      setTest({ state: "error", text: String(e) });
    }
  };
  return (
    <section className={`rounded-2xl border p-5 transition ${active ? "border-accent/60 bg-panel" : "border-line"}`}>
      <div className="flex items-center gap-3">
        <h3 className="flex-1 text-base font-semibold">{info.name}</h3>
        <button type="button" onClick={() => api.openLink(info.key_url).catch(fail)} className="flex items-center gap-1.5 text-[13px] text-muted hover:text-ink">
          {info.needs_key ? "Obtenir une clé" : "Installer Ollama"} <ExternalLink size={13} />
        </button>
        {active ? <span className="text-[13px] font-medium text-accent">Utilisé</span> : <Button className="h-8" onClick={() => void saveSettings({ provider: info.id })}>Utiliser</Button>}
      </div>
      <div className="mt-4 grid grid-cols-[6rem_minmax(0,1fr)] items-center gap-x-4 gap-y-3">
        {info.needs_key && (
          <>
            <span className="text-muted">Clé API</span>
            <SecretField name={`provider:${info.id}`} label={`Clé API ${info.name}`} />
          </>
        )}
        <span className="text-muted">Modèle</span>
        <ModelPicker provider={info.id} className="max-w-80 rounded-lg border border-line" />
        <span className="text-muted">Adresse</span>
        <SavedInput value={settings.base_urls[info.id] ?? ""} placeholder={info.base_url} aria-label={`Adresse de ${info.name}`} onSave={(v) => void saveSettings({ base_urls: { ...settings.base_urls, [info.id]: v.trim() } })} />
      </div>
      <div className="mt-4 flex items-center gap-3">
        <Button disabled={!ready || test.state === "busy"} onClick={() => void check()}>
          {test.state === "busy" && <LoaderCircle size={15} className="animate-spin" />} Tester la connexion
        </Button>
        <span role="status" className={`selectable min-w-0 flex-1 text-[13px] ${test.state === "error" ? "text-danger" : "text-ok"}`}>{test.text}</span>
      </div>
    </section>
  );
}

function Models() {
  const { boot, saveSettings } = useApp();
  return (
    <>
      <p className="mb-5 max-w-prose text-muted">Les clés sont gardées dans le Gestionnaire d'identification Windows. Elles ne sont ni affichées ni transmises au modèle.</p>
      <div className="space-y-4">{boot!.providers.map((p) => <Provider key={p.id} info={p} />)}</div>
      <div className="mt-6">
        <Row title="Effort de réflexion" hint="Plus d'effort : meilleurs résultats sur les tâches difficiles, mais plus lent et plus cher. Appliqué par Anthropic, OpenAI et OpenRouter, si le modèle le permet.">
          <Select value={boot!.settings.effort} aria-label="Effort de réflexion" onChange={(e) => void saveSettings({ effort: e.target.value as Settings["effort"] })}>
            <option value="auto">Réglage du modèle</option>
            <option value="low">Faible</option>
            <option value="medium">Moyen</option>
            <option value="high">Élevé</option>
          </Select>
        </Row>
      </div>
    </>
  );
}

function Plugins() {
  const { boot, saveSettings } = useApp();
  const { settings } = boot!;
  const update = (id: string, patch: { enabled?: boolean; policy?: Policy }) =>
    void saveSettings({ plugins: { ...settings.plugins, [id]: { ...(settings.plugins[id] ?? { enabled: true, policy: "standard" }), ...patch } } });
  return (
    <>
      <p className="mb-2 max-w-prose text-muted">Un plugin désactivé est invisible pour l'agent. Les actions critiques, comme supprimer un fichier ou lire un secret, demandent toujours votre accord.</p>
      {boot!.plugins.map((p) => {
        const s = settings.plugins[p.id] ?? { enabled: true, policy: "standard" as Policy };
        return (
          <div key={p.id} className="border-b border-line py-5 last:border-0">
            <div className="flex items-start gap-4">
              <div className="min-w-0 flex-1">
                <h3 className="font-medium">{p.name}</h3>
                <p className="text-[13px] text-muted">{p.description}</p>
                <p className="mt-1.5 font-mono text-xs text-muted">{p.tools.join("  ")}</p>
              </div>
              {p.core ? (
                <span className="text-[13px] text-muted">Toujours actif</span>
              ) : (
                <>
                  <Select className="max-w-52" value={s.policy} disabled={!s.enabled} aria-label={`Confirmations de ${p.name}`} onChange={(e) => update(p.id, { policy: e.target.value as Policy })}>
                    <option value="strict">Demander pour tout</option>
                    <option value="standard">Demander si sensible</option>
                    <option value="auto">Automatique</option>
                  </Select>
                  <div className="pt-1.5"><Switch checked={s.enabled} label={`Activer ${p.name}`} onChange={(enabled) => update(p.id, { enabled })} /></div>
                </>
              )}
            </div>
            {p.id === "commands" && s.enabled && s.policy === "auto" && (
              <p className="mt-3 text-[13px] text-warn">En mode automatique, l'agent exécute des commandes avec vos droits Windows sans vous consulter. Réservez-le à un dossier que vous pouvez perdre.</p>
            )}
            {p.id === "web" && s.enabled && (
              <div className="mt-4 flex flex-wrap items-center gap-3">
                <Select className="max-w-60" value={settings.search_engine} aria-label="Moteur de recherche" onChange={(e) => void saveSettings({ search_engine: e.target.value as Settings["search_engine"] })}>
                  <option value="duckduckgo">DuckDuckGo, sans clé</option>
                  <option value="brave">Brave Search API</option>
                  <option value="tavily">Tavily</option>
                </Select>
                {settings.search_engine !== "duckduckgo" && <div className="w-full max-w-sm"><SecretField key={settings.search_engine} name={`search:${settings.search_engine}`} label="Clé du moteur de recherche" /></div>}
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
      <p className="mb-5 max-w-prose text-muted">Déclarez une API pour que l'agent puisse l'appeler. Son secret est ajouté par MOCHI au moment de l'envoi, et seulement vers l'adresse indiquée.</p>
      <div className="space-y-4">
        {list.map((c) => (
          <section key={c.id} className="rounded-2xl border border-line p-5">
            <div className="flex items-start gap-3">
              <div className="min-w-0 flex-1">
                <h3 className="font-semibold">{c.name}</h3>
                <p className="selectable truncate font-mono text-[13px] text-muted">{c.base_url}</p>
                {c.description && <p className="mt-1 text-muted">{c.description}</p>}
              </div>
              <IconButton label={`Supprimer ${c.name}`} onClick={() => void saveSettings({ connectors: list.filter((x) => x.id !== c.id) })}><Trash2 size={16} /></IconButton>
            </div>
            {c.auth_header && <div className="mt-4 max-w-md"><SecretField name={`connector:${c.id}`} label={`Secret de ${c.name}`} /></div>}
          </section>
        ))}
        {!list.length && !draft && <p className="text-muted">Aucun connecteur.</p>}
        {draft ? (
          <form
            className="grid grid-cols-2 gap-4 rounded-2xl border border-line bg-panel p-5"
            onSubmit={async (e) => {
              e.preventDefault();
              const c = { ...draft, id: crypto.randomUUID(), name: draft.name.trim(), base_url: draft.base_url.trim() };
              if (await saveSettings({ connectors: [...list, c] })) setDraft(null);
            }}
          >
            <label className="space-y-1.5"><span className="text-muted">Nom</span><Input autoFocus required value={draft.name} onChange={set("name")} /></label>
            <label className="space-y-1.5"><span className="text-muted">Adresse de base</span><Input required value={draft.base_url} onChange={set("base_url")} placeholder="https://api.exemple.com/v1" /></label>
            <label className="col-span-2 space-y-1.5"><span className="text-muted">À quoi sert-elle ? L'agent lit cette description.</span><Input value={draft.description} onChange={set("description")} /></label>
            <label className="space-y-1.5"><span className="text-muted">En-tête d'authentification, vide si aucun</span><Input value={draft.auth_header} onChange={set("auth_header")} /></label>
            <label className="space-y-1.5"><span className="text-muted">Préfixe de la valeur</span><Input value={draft.auth_prefix} onChange={set("auth_prefix")} /></label>
            <div className="col-span-2 flex justify-end gap-2">
              <Button onClick={() => setDraft(null)}>Annuler</Button>
              <Button type="submit" tone="primary">Ajouter</Button>
            </div>
          </form>
        ) : (
          <Button onClick={() => setDraft(empty)}><Plus size={16} /> Ajouter un connecteur</Button>
        )}
      </div>
    </>
  );
}

const kinds = { preference: "Préférence", fact: "Fait", project: "Projet" };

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
      <Row title="Mémoire à long terme" hint="Quand elle est active, vos souvenirs sont joints aux nouvelles demandes et l'agent peut en ajouter.">
        <Switch checked={boot!.settings.memory_enabled} label="Mémoire à long terme" onChange={(memory_enabled) => void saveSettings({ memory_enabled })} />
      </Row>
      <form
        className="mt-6 flex gap-2"
        onSubmit={(e) => {
          e.preventDefault();
          if (!content.trim()) return;
          void act(api.addMemory(kind, content).then(() => setContent("")));
        }}
      >
        <Select className="max-w-36" value={kind} aria-label="Type de souvenir" onChange={(e) => setKind(e.target.value)}>
          <option value="preference">Préférence</option>
          <option value="fact">Fait</option>
        </Select>
        <Input value={content} onChange={(e) => setContent(e.target.value)} placeholder="Par exemple : je préfère TypeScript" aria-label="Nouveau souvenir" />
        <Button type="submit" tone="primary" disabled={!content.trim()}>Ajouter</Button>
      </form>
      <Input className="mt-6 max-w-sm" value={query} onChange={(e) => setQuery(e.target.value)} placeholder="Filtrer les souvenirs" aria-label="Filtrer les souvenirs" />
      <ul className="mt-3 divide-y divide-line">
        {list?.map((m) => (
          <li key={m.id} className="flex items-center gap-3 py-2.5">
            <span className="w-24 shrink-0 text-[13px] text-muted" title={m.workspace ?? undefined}>{kinds[m.kind]}</span>
            <SavedInput value={m.content} aria-label="Souvenir" className="border-transparent bg-transparent hover:border-line" onSave={(v) => void act(api.updateMemory(m.id, v))} />
            <IconButton label="Supprimer ce souvenir" onClick={() => void act(api.deleteMemory(m.id))}><Trash2 size={15} /></IconButton>
          </li>
        ))}
      </ul>
      {list && !list.length && <p className="mt-4 text-muted">{query ? "Aucun souvenir trouvé." : "Aucun souvenir."}</p>}
    </>
  );
}

function General() {
  const { boot, saveSettings } = useApp();
  return (
    <>
      <Row title="Thème">
        <Select value={boot!.settings.theme} aria-label="Thème" onChange={(e) => void saveSettings({ theme: e.target.value as Settings["theme"] })}>
          <option value="dark">Sombre</option>
          <option value="light">Clair</option>
        </Select>
      </Row>
      <Row title="Étapes par tâche" hint="Nombre maximal d'échanges avec le modèle avant une pause."><NumberInput name="max_steps" label="Étapes par tâche" /></Row>
      <Row title="Durée maximale d'une commande" hint="En secondes. La commande et ses processus sont ensuite arrêtés."><NumberInput name="command_timeout_secs" label="Durée maximale d'une commande" /></Row>
      <Row title="Taille de la conversation envoyée" hint="En jetons, pour les modèles en ligne. Au-delà, les anciens résultats sont allégés. À réduire si votre modèle accepte moins."><NumberInput name="context_tokens" label="Taille de la conversation envoyée" /></Row>
      <Row title="Contexte Ollama" hint="En jetons. Une valeur élevée demande plus de mémoire vidéo."><NumberInput name="ollama_num_ctx" label="Contexte Ollama" /></Row>
    </>
  );
}

const tabs: { id: SettingsTab; name: string; view: () => React.ReactNode }[] = [
  { id: "models", name: "Modèles IA", view: () => <Models /> },
  { id: "plugins", name: "Plugins", view: () => <Plugins /> },
  { id: "connectors", name: "Connecteurs API", view: () => <Connectors /> },
  { id: "memory", name: "Mémoire", view: () => <MemoryTab /> },
  { id: "general", name: "Général", view: () => <General /> },
];

export function SettingsPage() {
  const { tab, show } = useApp();
  return (
    <div className="h-full overflow-y-auto">
      <div className="mx-auto max-w-3xl px-8 py-10">
        <h1 className="text-2xl font-semibold tracking-tight">Paramètres</h1>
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
