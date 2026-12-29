import { CircleAlert, FolderPlus, LoaderCircle, Power, PowerOff, Trash2 } from "lucide-react";
import { useCallback, useEffect, useState, type ReactNode } from "react";
import { Mochi, type Mood } from "../components/Mochi";
import { Button, IconButton } from "../components/ui";
import { useApp } from "../hooks/useApp";
import { api } from "../services/api";
import { BRAIN, fileSize, modelId, primary } from "../services/brain";
import { tr } from "../services/i18n";
import type { BrainModel, BrainStatus } from "../services/types";

type Tab = "dashboard" | "models" | "training";
const tabs: { id: Tab; name: string }[] = [
  { id: "dashboard", name: tr("Tableau de bord", "Dashboard") },
  { id: "models", name: tr("Modèles", "Models") },
  { id: "training", name: tr("Entraînement", "Training") },
];

const states: Record<BrainStatus["state"], { title: string; text: string; mood: Mood }> = {
  absent: { title: tr("Pas encore de modèle", "No model yet"), text: tr("Mochi Brain fait travailler MOCHI avec un modèle installé sur ce PC, sans clé. Le modèle est à part : indiquez son dossier. En attendant, MOCHI travaille avec vos autres fournisseurs.", "Mochi Brain lets MOCHI work with a model installed on this PC, without a key. The model is separate: point to its folder. Until then, MOCHI works with your other providers."), mood: "waiting" },
  unloaded: { title: tr("Installé, au repos", "Installed, at rest"), text: tr("Le modèle est sur ce PC. Chargez-le pour vous en servir.", "The model is on this PC. Load it to use it."), mood: "idle" },
  loading: { title: tr("Chargement", "Loading"), text: tr("MOCHI vérifie les fichiers, puis prépare le modèle. Cela peut prendre quelques minutes.", "MOCHI checks the files, then prepares the model. This may take a few minutes."), mood: "thinking" },
  ready: { title: tr("Prêt", "Ready"), text: tr("Le modèle répond sur ce PC. Rien n'est envoyé ailleurs.", "The model answers on this PC. Nothing is sent elsewhere."), mood: "idle" },
  failed: { title: tr("Chargement impossible", "Could not load"), text: "", mood: "failed" },
};

function Line({ name, children }: { name: string; children: ReactNode }) {
  return (
    <div className="grid grid-cols-[11rem_minmax(0,1fr)] gap-4 border-b border-line py-3 last:border-0">
      <dt className="text-muted">{name}</dt>
      <dd className="selectable min-w-0 break-words">{children}</dd>
    </div>
  );
}

function Problems({ list, tone }: { list: string[]; tone: "text-danger" | "text-warn" }) {
  return list.map((p) => (
    <p key={p} className={`selectable flex gap-2 text-[13px] ${tone}`}>
      <CircleAlert size={15} className="mt-0.5 shrink-0" /> <span className="min-w-0 break-words">{p}</span>
    </p>
  ));
}

interface Shared {
  status: BrainStatus;
  busy: boolean;
  act: (work: () => Promise<unknown>) => Promise<void>;
}

/** Charger ou décharger, selon l'état. */
function Lifecycle({ status, busy, act }: Shared) {
  if (status.state === "ready" || status.state === "loading") {
    return <Button disabled={busy || status.state === "loading"} onClick={() => void act(api.brainUnload)}><PowerOff size={15} /> {tr("Décharger", "Unload")}</Button>;
  }
  return (
    <Button tone="primary" disabled={busy || !!primary(status)?.problems.length || !primary(status)} onClick={() => void act(api.brainLoad)}>
      <Power size={15} /> {tr("Charger", "Load")}
    </Button>
  );
}

function Dashboard({ status, busy, act, show }: Shared & { show: (t: Tab) => void }) {
  const { boot, saveSettings, fail } = useApp();
  const { settings } = boot!;
  const [memories, setMemories] = useState<number | null>(null);
  useEffect(() => void api.memories("").then((l) => setMemories(l.length), fail), [fail]);
  const model = primary(status);
  const state = states[status.state];
  const used = settings.provider === BRAIN;
  const remembering = settings.memory_enabled && settings.plugins.memory?.enabled !== false;
  return (
    <>
      <section className="flex flex-wrap items-center gap-6 rounded-2xl border border-line bg-panel p-6">
        <Mochi size={84} mood={state.mood} avatar="antenna" />
        <div className="min-w-60 flex-1">
          <h2 role="status" className="flex items-center gap-2 text-lg font-semibold">
            {status.state === "loading" && <LoaderCircle size={17} className="animate-spin text-accent" />} {state.title}
          </h2>
          <p className="selectable mt-1 text-muted">{status.error ?? state.text}</p>
        </div>
        <div className="flex gap-2">
          {status.state === "absent" ? <Button onClick={() => show("models")}>{tr("Voir les modèles", "See models")}</Button> : <Lifecycle status={status} busy={busy} act={act} />}
          {status.state === "ready" && !used && <Button tone="primary" onClick={() => void saveSettings({ provider: BRAIN, models: { ...settings.models, [BRAIN]: status.loaded! } })}>{tr("Utiliser dans MOCHI", "Use in MOCHI")}</Button>}
        </div>
      </section>
      <dl className="mt-6">
        <Line name={tr("Version", "Version")}>{model?.manifest ? modelId(model) : tr("Aucune", "None")}</Line>
        <Line name={tr("Réponses sur ce PC", "Answers on this PC")}>
          {status.inference_error ? <span className="text-danger">{status.inference_error}</span>
            : status.state !== "ready" ? tr("Indisponibles tant qu'aucun modèle n'est chargé", "Unavailable until a model is loaded")
            : status.preparing ? tr("Lit les consignes de MOCHI. Vous pouvez déjà écrire, la première réponse attendra un peu.", "Reading MOCHI's instructions. You can already write, the first answer will wait a little.")
            : status.active_requests ? tr(`${status.active_requests} en cours`, `${status.active_requests} in progress`) : tr("Disponibles", "Available")}
        </Line>
        <Line name={tr("Moteur d'inférence", "Inference engine")}>{status.runtimes.join(", ") || tr("Aucun dans cette version de MOCHI", "None in this version of MOCHI")}</Line>
        <Line name={tr("Mémoire", "Memory")}>
          {!remembering ? tr("Désactivée dans les paramètres", "Off in settings") : memories === null ? "" : tr(`Active, ${memories} souvenir${memories > 1 ? "s" : ""}. C'est la mémoire de MOCHI, commune à tous les modèles.`, `On, ${memories} ${memories === 1 ? "memory" : "memories"}. This is MOCHI's own memory, shared by every model.`)}
        </Line>
        <Line name={tr("Utilisé par MOCHI", "Used by MOCHI")}>{used ? tr("Oui, et par les agents qui suivent le réglage général", "Yes, and by the agents that follow the general setting") : tr(`Non, MOCHI utilise ${boot!.providers.find((p) => p.id === settings.provider)?.name}`, `No, MOCHI uses ${boot!.providers.find((p) => p.id === settings.provider)?.name}`)}</Line>
      </dl>
    </>
  );
}

function ModelCard({ m, status, busy, act }: Shared & { m: BrainModel }) {
  const active = m.path === status.active;
  const locked = busy || status.state === "ready" || status.state === "loading";
  return (
    <li className={`rounded-2xl border p-5 ${active ? "border-accent/60 bg-panel" : "border-line"}`}>
      <div className="flex flex-wrap items-center gap-3">
        <h3 className="min-w-0 flex-1 truncate text-base font-semibold">{m.manifest ? `${m.manifest.name} ${m.manifest.version}` : tr("Modèle introuvable", "Model not found")}</h3>
        {active ? <Lifecycle status={status} busy={busy} act={act} /> : <Button disabled={locked || !m.manifest} onClick={() => void act(() => api.brainSelect(m.path))}>{tr("Choisir cette version", "Choose this version")}</Button>}
        <IconButton label={tr("Retirer de la liste, sans supprimer les fichiers", "Remove from the list, without deleting the files")} disabled={active && locked} onClick={() => void act(() => api.brainForget(m.path))}><Trash2 size={15} /></IconButton>
      </div>
      <dl className="mt-3">
        <Line name={tr("Emplacement", "Location")}><span className="font-mono text-[13px]">{m.path}</span></Line>
        {m.manifest && (
          <>
            <Line name={tr("Taille", "Size")}>{fileSize(m.size)}</Line>
            <Line name={tr("Contexte", "Context")}>{tr(`${m.manifest.context_length.toLocaleString("fr")} jetons`, `${m.manifest.context_length.toLocaleString("en")} tokens`)}</Line>
            {m.manifest.license && <Line name={tr("Origine et licence", "Origin and license")}>{m.manifest.license}</Line>}
            <Line name={tr("Sait utiliser", "Can use")}>{[m.manifest.tools && tr("les outils", "tools"), m.manifest.images && tr("les images", "images")].filter(Boolean).join(", ") || tr("le texte seulement", "text only")}</Line>
          </>
        )}
        <Line name={tr("Compatibilité", "Compatibility")}>
          <div className="space-y-1.5">
            {m.problems.length ? <Problems list={m.problems} tone="text-danger" /> : <span className="text-ok">{tr("Compatible", "Compatible")}</span>}
            <Problems list={m.warnings} tone="text-warn" />
          </div>
        </Line>
      </dl>
    </li>
  );
}

function Models(p: Shared) {
  return (
    <>
      <div className="flex flex-wrap items-center justify-between gap-4">
        <p className="max-w-prose text-muted">{tr("MOCHI ne télécharge aucun modèle. Indiquez le dossier de celui que vous avez : rien n'est copié ni modifié.", "MOCHI downloads no model. Point to the folder of the one you have: nothing is copied or changed.")}</p>
        <Button disabled={p.busy} onClick={() => void p.act(api.brainAdd)}><FolderPlus size={15} /> {tr("Ajouter un dossier", "Add a folder")}</Button>
      </div>
      {p.status.models.length ? (
        <ul className="mt-5 space-y-4">{p.status.models.map((m) => <ModelCard key={m.path} m={m} {...p} />)}</ul>
      ) : (
        <p className="mt-8 text-muted">{tr("Aucun modèle installé.", "No models installed.")}</p>
      )}
    </>
  );
}

function Training({ status }: { status: BrainStatus }) {
  const show = useApp((s) => s.show);
  const missing = tr("Indisponible : aucun moteur d'entraînement n'est intégré.", "Unavailable: no training engine is integrated.");
  const versions = status.models.filter((m) => m.manifest);
  return (
    <>
      <p className="max-w-prose text-muted">{tr("MOCHI ne sait pas encore entraîner un modèle. Rien ne s'entraîne aujourd'hui, et une nouvelle version ne remplacera jamais celle que vous utilisez sans votre accord.", "MOCHI cannot train a model yet. Nothing is being trained today, and a new version will never replace the one you use without your approval.")}</p>
      <dl className="mt-6">
        <Line name={tr("Sessions", "Sessions")}><span className="text-muted">{missing}</span></Line>
        <Line name={tr("Données", "Datasets")}><span className="text-muted">{missing}</span></Line>
        <Line name={tr("Progression", "Progress")}><span className="text-muted">{missing}</span></Line>
        <Line name={tr("Évaluation", "Evaluation")}><span className="text-muted">{missing}</span></Line>
        <Line name={tr("Versions installées", "Installed versions")}>{versions.length ? versions.map(modelId).join(", ") : <span className="text-muted">{tr("Aucune", "None")}</span>}</Line>
      </dl>
      <p className="mt-6 text-[13px] text-muted">
        {tr("Dès maintenant, MOCHI retient vos corrections et ses leçons dans", "Right now, MOCHI keeps your corrections and its lessons in")}{" "}
        <button type="button" className="underline underline-offset-2 hover:text-ink" onClick={() => show("learning")}>{tr("Apprentissage", "Learning")}</button>.
      </p>
    </>
  );
}

export function BrainPage() {
  const fail = useApp((s) => s.fail);
  const [status, setStatus] = useState<BrainStatus | null>(null);
  const [tab, setTab] = useState<Tab>("dashboard");
  const [busy, setBusy] = useState(false);
  const refresh = useCallback(() => api.brainStatus().then(setStatus, fail), [fail]);
  useEffect(() => {
    void refresh();
    // L'état change aussi sans cette page : une réponse en cours, un chargement lancé avant.
    const timer = setInterval(() => void refresh(), 2000);
    return () => clearInterval(timer);
  }, [refresh]);
  const act = async (work: () => Promise<unknown>) => {
    setBusy(true);
    const done = work().catch(fail);
    // Montre « Chargement » sans attendre la fin.
    setTimeout(() => void refresh(), 100);
    await done;
    await refresh();
    setBusy(false);
  };
  return (
    <div className="h-full overflow-y-auto">
      <div className="mx-auto max-w-3xl px-8 py-10">
        <h1 className="text-2xl font-semibold tracking-tight">Mochi Brain</h1>
        <div role="tablist" aria-label="Mochi Brain" className="mt-5 flex gap-6 border-b border-line">
          {tabs.map((t) => (
            <button key={t.id} type="button" role="tab" aria-selected={tab === t.id} onClick={() => setTab(t.id)} className={`-mb-px border-b-2 pb-2.5 transition ${tab === t.id ? "border-accent" : "border-transparent text-muted hover:text-ink"}`}>
              {t.name}
            </button>
          ))}
        </div>
        {status && (
          <div role="tabpanel" className="mt-7">
            {tab === "dashboard" && <Dashboard status={status} busy={busy} act={act} show={setTab} />}
            {tab === "models" && <Models status={status} busy={busy} act={act} />}
            {tab === "training" && <Training status={status} />}
          </div>
        )}
      </div>
    </div>
  );
}
