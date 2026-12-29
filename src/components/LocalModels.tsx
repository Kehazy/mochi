import { CircleAlert, FolderPlus, Trash2 } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { useApp } from "../hooks/useApp";
import { api } from "../services/api";
import { BRAIN, fileSize, modelId } from "../services/brain";
import { tr } from "../services/i18n";
import type { BrainStatus } from "../services/types";
import { Button, IconButton } from "./ui";

/** Modèles Mochi Brain de ce PC. On les choisit dans la discussion ; ici, on en ajoute ou on en retire. */
export function LocalModels() {
  const { boot, saveSettings, fail } = useApp();
  const { settings } = boot!;
  const [status, setStatus] = useState<BrainStatus | null>(null);
  const refresh = useCallback(() => api.brainStatus().then(setStatus, fail), [fail]);
  useEffect(() => void refresh(), [refresh, settings]);
  const act = (work: () => Promise<unknown>) => void work().catch(fail).then(refresh);
  if (!status) return null;
  const active = settings.provider === BRAIN;
  return (
    <section className={`mt-4 rounded-2xl border p-5 ${active ? "border-accent/60 bg-panel" : "border-line"}`}>
      <div className="flex items-center gap-3">
        <h3 className="flex-1 text-base font-semibold">{tr("Mochi Brain, sur ce PC", "Mochi Brain, on this PC")}</h3>
        {active && <span className="text-[13px] font-medium text-accent">{tr("Utilisé", "In use")}</span>}
        <Button className="h-8" onClick={() => act(api.brainAdd)}><FolderPlus size={15} /> {tr("Ajouter un modèle", "Add a model")}</Button>
      </div>
      <p className="mt-2 max-w-prose text-[13px] text-muted">
        {status.runtimes.length
          ? tr("Sans clé, et rien n'est envoyé. Indiquez le dossier du modèle, puis choisissez-le dans la discussion : il se charge tout seul.", "No key, and nothing is sent. Point to the model folder, then choose it in the chat: it loads by itself.")
          : tr("Cette version de MOCHI ne contient pas de moteur pour les modèles locaux.", "This version of MOCHI has no engine for local models.")}
      </p>
      {active && status.error && <p className="selectable mt-2 text-[13px] text-danger">{status.error}</p>}
      <ul className="mt-2 divide-y divide-line">
        {status.models.map((m) => {
          const id = modelId(m);
          const used = active && settings.models[BRAIN] === id;
          return (
            <li key={m.path} className="flex items-center gap-3 py-3">
              <div className="min-w-0 flex-1">
                <p className="truncate font-medium">{id || tr("Modèle introuvable", "Model not found")} {m.manifest && <span className="font-normal text-muted">{fileSize(m.size)}</span>}</p>
                <p className="selectable truncate font-mono text-xs text-muted" title={m.path}>{m.path}</p>
                {m.manifest?.license && <p className="selectable text-[13px] text-muted">{m.manifest.license}</p>}
                {[...m.problems, ...m.warnings].map((p) => (
                  <p key={p} className={`selectable flex gap-2 text-[13px] ${m.problems.includes(p) ? "text-danger" : "text-warn"}`}><CircleAlert size={14} className="mt-0.5 shrink-0" /> {p}</p>
                ))}
              </div>
              {used ? null : <Button className="h-8" disabled={m.problems.length > 0} onClick={() => void saveSettings({ provider: BRAIN, models: { ...settings.models, [BRAIN]: id } })}>{tr("Utiliser", "Use")}</Button>}
              <IconButton label={tr(`Retirer ${id} de la liste, sans supprimer ses fichiers`, `Remove ${id} from the list, without deleting its files`)} onClick={() => act(() => api.brainForget(m.path))}><Trash2 size={15} /></IconButton>
            </li>
          );
        })}
      </ul>
    </section>
  );
}
