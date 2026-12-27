import { Check, ChevronDown, LoaderCircle, Search } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { useApp } from "../hooks/useApp";
import { api } from "../services/api";
import { tr } from "../services/i18n";

interface Props {
  provider: string;
  up?: boolean;
  className?: string;
  /** Sans ces deux propriétés, le choix porte sur le réglage général. */
  value?: string;
  onChoose?: (id: string) => void;
}

/** Choix du modèle, à partir de la liste réelle renvoyée par le fournisseur. */
export function ModelPicker({ provider, up, className = "", value, onChoose }: Props) {
  const { boot, saveSettings } = useApp();
  const [open, setOpen] = useState(false);
  const [models, setModels] = useState<{ id: string; name: string }[] | null>(null);
  const [failure, setFailure] = useState("");
  const [query, setQuery] = useState("");
  const root = useRef<HTMLDivElement>(null);
  const settings = boot!.settings;
  const info = boot!.providers.find((p) => p.id === provider)!;
  const current = value ?? settings.models[provider] ?? "";
  const ready = !info.needs_key || boot!.secrets[`provider:${provider}`];

  useEffect(() => {
    if (!open) return;
    let alive = true;
    setModels(null);
    setFailure("");
    setQuery("");
    if (ready) {
      api.listModels(provider).then(
        (m) => alive && setModels(m),
        (e) => alive && setFailure(String(e)),
      );
    } else setFailure(tr(`Ajoutez une clé ${info.name} pour voir ses modèles.`, `Add a key for ${info.name} to see its models.`));
    const close = (e: PointerEvent) => !root.current?.contains(e.target as Node) && setOpen(false);
    window.addEventListener("pointerdown", close);
    return () => {
      alive = false;
      window.removeEventListener("pointerdown", close);
    };
  }, [open, provider, ready, info.name]);

  const choose = (id: string) => {
    setOpen(false);
    if (onChoose) return onChoose(id);
    void saveSettings({ models: { ...settings.models, [provider]: id } });
  };
  const q = query.trim().toLowerCase();
  const found = (models ?? []).filter((m) => `${m.id} ${m.name}`.toLowerCase().includes(q)).slice(0, 200);
  const exact = found.some((m) => m.id.toLowerCase() === q);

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
                  if (found[0] && !exact) choose(found[0].id);
                  else if (query.trim()) choose(query.trim());
                }
              }}
              placeholder={tr(`Modèles ${info.name}`, `${info.name} models`)}
              aria-label={tr("Chercher un modèle", "Search for a model")}
              className="h-10 min-w-0 flex-1 bg-transparent focus:outline-none"
            />
          </div>
          <div role="listbox" className="max-h-72 overflow-y-auto p-1.5">
            {!models && !failure && (
              <p className="flex items-center gap-2 px-2.5 py-2 text-muted">
                <LoaderCircle size={14} className="animate-spin" /> {tr("Chargement", "Loading")}
              </p>
            )}
            {failure && <p className="selectable px-2.5 py-2 text-[13px] text-danger">{failure}</p>}
            {found.map((m) => (
              <button
                key={m.id}
                type="button"
                role="option"
                aria-selected={m.id === current}
                onClick={() => choose(m.id)}
                className="flex w-full items-center gap-2 rounded-lg px-2.5 py-1.5 text-left hover:bg-line/60"
              >
                <span className="min-w-0 flex-1">
                  <span className="block truncate">{m.name}</span>
                  {m.name !== m.id && <span className="block truncate font-mono text-xs text-muted">{m.id}</span>}
                </span>
                {m.id === current && <Check size={15} className="text-accent" />}
              </button>
            ))}
            {q && !exact && (
              <button type="button" onClick={() => choose(query.trim())} className="w-full rounded-lg px-2.5 py-1.5 text-left text-[13px] text-muted hover:bg-line/60">
                {tr(`Utiliser l'identifiant « ${query.trim()} »`, `Use the identifier "${query.trim()}"`)}
              </button>
            )}
            {models && !found.length && !q && <p className="px-2.5 py-2 text-[13px] text-muted">{tr("Aucun modèle disponible.", "No models available.")}</p>}
          </div>
        </div>
      )}
    </div>
  );
}
