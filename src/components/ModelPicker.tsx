import { Check, ChevronDown, FolderPlus, LoaderCircle, Search } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { useApp } from "../hooks/useApp";
import { api } from "../services/api";
import { BRAIN, modelId } from "../services/brain";
import { tr } from "../services/i18n";

interface Props {
  provider: string;
  up?: boolean;
  className?: string;
  /** Propose les modèles de toutes les clés enregistrées ; en choisir un change aussi de fournisseur. */
  all?: boolean;
  /** Sans ces deux propriétés, le choix porte sur le réglage général. */
  value?: string;
  onChoose?: (id: string) => void;
}

interface Group {
  id: string;
  name: string;
  models: { id: string; name: string }[];
  failure: string;
}

/** Choix du modèle, à partir de la liste réelle renvoyée par chaque fournisseur. */
export function ModelPicker({ provider, up, className = "", all, value, onChoose }: Props) {
  const { boot, saveSettings, fail } = useApp();
  const [open, setOpen] = useState(false);
  const [groups, setGroups] = useState<Group[]>([]);
  const [waiting, setWaiting] = useState(0);
  const [query, setQuery] = useState("");
  /** MOCHI contient de quoi faire tourner un modèle sur ce PC. */
  const [engine, setEngine] = useState(false);
  const root = useRef<HTMLDivElement>(null);
  const settings = boot!.settings;
  const info = boot!.providers.find((p) => p.id === provider)!;
  const current = value ?? settings.models[provider] ?? "";
  const ready = boot!.providers.filter((p) => (all || p.id === provider) && (!p.needs_key || boot!.secrets[`provider:${p.id}`]));
  const asked = ready.map((p) => p.id).join();

  useEffect(() => {
    if (!open) return;
    let alive = true;
    setGroups([]);
    setQuery("");
    setWaiting(ready.length);
    if (asked.split(",").includes(BRAIN)) api.brainStatus().then((s) => alive && setEngine(s.runtimes.length > 0), fail);
    for (const p of ready) {
      const add = (g: Pick<Group, "models" | "failure">) => {
        if (!alive) return;
        setWaiting((n) => n - 1);
        // Un modèle local n'est pas installé partout : son absence n'est pas une erreur quand d'autres sont proposés.
        if (g.failure && !p.needs_key && all && provider !== p.id) return;
        setGroups((list) => [...list, { id: p.id, name: p.name, ...g }]);
      };
      api.listModels(p.id).then(
        (models) => add({ models, failure: "" }),
        (e) => add({ models: [], failure: String(e) }),
      );
    }
    const close = (e: PointerEvent) => !root.current?.contains(e.target as Node) && setOpen(false);
    window.addEventListener("pointerdown", close);
    return () => {
      alive = false;
      window.removeEventListener("pointerdown", close);
    };
  }, [open, provider, asked, all, fail]);

  const choose = (id: string, from = provider) => {
    setOpen(false);
    if (onChoose) return onChoose(id);
    void saveSettings({ ...(all ? { provider: from } : {}), models: { ...settings.models, [from]: id } });
  };
  const addLocal = async () => {
    try {
      const m = await api.brainAdd();
      if (m?.problems.length) fail(m.problems.join(" "));
      else if (m) choose(modelId(m), BRAIN);
    } catch (e) {
      fail(e);
    }
  };
  const q = query.trim().toLowerCase();
  // Le fournisseur utilisé d'abord, puis l'ordre des réglages.
  const order = (id: string) => (id === provider ? -1 : boot!.providers.findIndex((p) => p.id === id));
  const shown = groups
    .map((g) => ({ ...g, models: g.models.filter((m) => `${m.id} ${m.name} ${g.name}`.toLowerCase().includes(q)).slice(0, 200) }))
    .sort((a, b) => order(a.id) - order(b.id));
  const found = shown.flatMap((g) => g.models.map((m) => ({ ...m, from: g.id })));
  const exact = found.find((m) => m.id.toLowerCase() === q);

  return (
    <div ref={root} className={`relative ${className}`} onKeyDown={(e) => e.key === "Escape" && setOpen(false)}>
      <button
        type="button"
        aria-haspopup="listbox"
        aria-expanded={open}
        onClick={() => setOpen(!open)}
        className="flex h-8 w-full items-center gap-1.5 rounded-lg px-2.5 text-[13px] text-muted transition hover:bg-raised hover:text-ink"
      >
        <span className="min-w-0 truncate">{current || tr("Choisir un modèle", "Choose a model")}</span>
        <ChevronDown size={14} className="shrink-0" />
      </button>
      {open && (
        <div className={`absolute right-0 z-40 w-80 overflow-hidden rounded-xl border border-line bg-raised shadow-2xl ${up ? "bottom-full mb-2" : "top-full mt-2"}`}>
          <div className="flex items-center gap-2 border-b border-line px-3">
            <Search size={14} className="text-muted" />
            <input
              autoFocus
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") {
                  e.preventDefault();
                  const first = exact ?? found[0];
                  if (first) choose(first.id, first.from);
                  else if (query.trim()) choose(query.trim());
                }
              }}
              placeholder={all ? tr("Chercher parmi tous vos modèles", "Search all your models") : tr(`Modèles ${info.name}`, `${info.name} models`)}
              aria-label={tr("Chercher un modèle", "Search for a model")}
              className="h-10 min-w-0 flex-1 bg-transparent focus:outline-none"
            />
          </div>
          <div role="listbox" className="max-h-72 overflow-y-auto p-1.5">
            {!ready.length && <p className="px-2.5 py-2 text-[13px] text-danger">{tr(`Ajoutez une clé ${info.name} pour voir ses modèles.`, `Add a key for ${info.name} to see its models.`)}</p>}
            {shown.map((g) => (
              <div key={g.id} role="group" aria-label={g.name}>
                {all && (g.models.length > 0 || g.failure || (g.id === BRAIN && engine && !q)) && (
                  <p className="px-2.5 pb-1 pt-2 text-xs font-medium text-muted">{g.id === BRAIN ? tr("Mochi Brain, sur ce PC et sans clé", "Mochi Brain, on this PC, no key") : g.name}</p>
                )}
                {g.failure && <p className="selectable px-2.5 py-2 text-[13px] text-danger">{g.failure}</p>}
                {g.models.map((m) => {
                  const selected = m.id === current && g.id === provider;
                  return (
                    <button
                      key={m.id}
                      type="button"
                      role="option"
                      aria-selected={selected}
                      onClick={() => choose(m.id, g.id)}
                      className="flex w-full items-center gap-2 rounded-lg px-2.5 py-1.5 text-left hover:bg-line/60"
                    >
                      <span className="min-w-0 flex-1">
                        <span className="block truncate">{m.name}</span>
                        {m.name !== m.id && <span className="block truncate font-mono text-xs text-muted">{m.id}</span>}
                      </span>
                      {selected && <Check size={15} className="text-accent" />}
                    </button>
                  );
                })}
                {g.id === BRAIN && engine && !q && (
                  <button type="button" onClick={() => void addLocal()} className="flex w-full items-center gap-2 rounded-lg px-2.5 py-1.5 text-left text-muted hover:bg-line/60 hover:text-ink">
                    <FolderPlus size={14} className="shrink-0" /> {tr("Ajouter un modèle de ce PC", "Add a model from this PC")}
                  </button>
                )}
              </div>
            ))}
            {waiting > 0 && (
              <p className="flex items-center gap-2 px-2.5 py-2 text-muted">
                <LoaderCircle size={14} className="animate-spin" /> {tr("Chargement", "Loading")}
              </p>
            )}
            {q && !exact && (
              <button type="button" onClick={() => choose(query.trim())} className="w-full rounded-lg px-2.5 py-1.5 text-left text-[13px] text-muted hover:bg-line/60">
                {tr(`Utiliser l'identifiant « ${query.trim()} »`, `Use the identifier "${query.trim()}"`)}
              </button>
            )}
            {ready.length > 0 && !waiting && !found.length && !q && !shown.some((g) => g.failure) && <p className="px-2.5 py-2 text-[13px] text-muted">{tr("Aucun modèle disponible.", "No models available.")}</p>}
          </div>
        </div>
      )}
    </div>
  );
}
