import { FolderOpen, OctagonX, Plus, Rocket, SlidersHorizontal, Trash2, X } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { AgentCard } from "../components/team/AgentCard";
import { AgentEditor, blank } from "../components/team/AgentEditor";
import { MissionScreen, missionText, missionTone } from "../components/team/MissionScreen";
import { Button, folderName, IconButton, Input, when } from "../components/ui";
import { useApp } from "../hooks/useApp";
import { useTeam } from "../hooks/useTeam";
import { api } from "../services/api";
import type { TeamLimits, TeamMemory } from "../services/types";
import { tr } from "../services/i18n";

const limitFields: { key: keyof TeamLimits; label: string }[] = [
  { key: "max_tokens", label: tr("Jetons au total", "Total tokens") },
  { key: "max_minutes", label: tr("Durée en minutes", "Duration in minutes") },
  { key: "max_parallel", label: tr("Agents en même temps", "Agents at the same time") },
];

function Limits() {
  const { boot, saveSettings } = useApp();
  const team = boot!.settings.team;
  const [draft, setDraft] = useState(team);
  useEffect(() => setDraft(team), [team]);
  return (
    <div className="grid grid-cols-3 gap-4 border-t border-line px-4 py-4">
      {limitFields.map(({ key, label }) => (
        <label key={key}>
          <span className="mb-1 block text-[13px] text-muted">{label}</span>
          <Input
            type="number"
            min={1}
            value={draft[key]}
            onChange={(e) => setDraft({ ...draft, [key]: Math.max(0, Math.round(Number(e.target.value))) })}
            onBlur={() => draft[key] !== team[key] && void saveSettings({ team: draft })}
          />
        </label>
      ))}
    </div>
  );
}

function Launcher() {
  const { start, attempt } = useTeam();
  const [text, setText] = useState("");
  const [folder, setFolder] = useState<string | null>(null);
  const [limits, setLimits] = useState(false);
  const [busy, setBusy] = useState(false);
  const launch = async () => {
    if (!text.trim() || busy) return;
    setBusy(true);
    if (await start(text, folder)) setText("");
    setBusy(false);
  };
  return (
    <section aria-label={tr("Nouvelle mission", "New mission")} className="rounded-2xl border border-line bg-panel transition focus-within:border-muted/60">
      <textarea
        rows={3}
        value={text}
        onChange={(e) => setText(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter" && e.ctrlKey) {
            e.preventDefault();
            void launch();
          }
        }}
        placeholder={tr("Confiez une mission au Manager. Il compose l'équipe et répartit le travail.", "Give the Manager a mission. It puts the team together and distributes the work.")}
        aria-label={tr("Objectif de la mission", "Mission objective")}
        className="block w-full resize-none bg-transparent px-4 pt-3.5 text-[15px] placeholder:text-muted/80 focus:outline-none"
      />
      <div className="flex items-center gap-1 p-2">
        <button type="button" title={folder ?? undefined} onClick={() => void attempt(async () => setFolder((await api.pickFolder()) ?? folder))} className="flex h-8 min-w-0 items-center gap-2 rounded-lg px-2.5 text-[13px] text-muted transition hover:bg-raised hover:text-ink">
          <FolderOpen size={15} className={folder ? "text-accent" : ""} /> <span className="truncate">{folder ? folderName(folder) : tr("Choisir le dossier commun", "Choose the shared folder")}</span>
        </button>
        {folder && <IconButton label={tr("Retirer le dossier", "Remove folder")} className="size-6" onClick={() => setFolder(null)}><X size={13} /></IconButton>}
        <button type="button" aria-expanded={limits} onClick={() => setLimits(!limits)} className="flex h-8 items-center gap-2 rounded-lg px-2.5 text-[13px] text-muted transition hover:bg-raised hover:text-ink">
          <SlidersHorizontal size={15} /> {tr("Limites", "Limits")}
        </button>
        <Button tone="primary" className="ml-auto" disabled={!text.trim() || busy} onClick={() => void launch()}><Rocket size={16} /> {tr("Lancer la mission", "Start mission")}</Button>
      </div>
      {limits && <Limits />}
    </section>
  );
}

function SharedMemory() {
  const fail = useApp((s) => s.fail);
  const [list, setList] = useState<TeamMemory[] | null>(null);
  const [text, setText] = useState("");
  const load = useCallback(() => void api.agentHistory(null).then((h) => setList(h.memories), fail), [fail]);
  useEffect(load, [load]);
  return (
    <section>
      <h2 className="text-base font-semibold">{tr("Mémoire partagée", "Shared memory")}</h2>
      <p className="mb-3 text-[13px] text-muted">{tr("Consultée par les agents qui y ont accès.", "Consulted by the agents that have access to it.")}</p>
      <form className="flex max-w-xl gap-2" onSubmit={(e) => { e.preventDefault(); if (text.trim()) void api.addTeamMemory(null, text).then(() => setText(""), fail).finally(load); }}>
        <Input value={text} onChange={(e) => setText(e.target.value)} placeholder={tr("Information utile à toute l'équipe", "Information useful to the whole team")} aria-label={tr("Nouveau souvenir partagé", "New shared memory")} />
        <Button type="submit" disabled={!text.trim()}>{tr("Ajouter", "Add")}</Button>
      </form>
      <ul className="mt-2 max-w-3xl divide-y divide-line">
        {list?.map((m) => (
          <li key={m.id} className="flex items-start gap-3 py-2.5">
            <span className="min-w-0 flex-1"><span className="selectable block break-words">{m.content}</span><span className="text-xs text-muted">{tr("Par", "By")} {m.author}{m.workspace && `, ${tr("pour", "for")} ${folderName(m.workspace)}`}</span></span>
            <IconButton label={tr("Supprimer ce souvenir partagé", "Delete this shared memory")} onClick={() => void api.deleteTeamMemory(m.id).catch(fail).finally(load)}><Trash2 size={15} /></IconButton>
          </li>
        ))}
      </ul>
    </section>
  );
}

function Dashboard() {
  const { agents, missions, running, waiting, open, edit, attempt } = useTeam();
  const current = missions.find((m) => running.includes(m.id));
  const [view, setView] = useState<Awaited<ReturnType<typeof api.mission>> | null>(null);
  // Aperçu de la mission en cours pour les cartes d'agents, rafraîchi tant qu'elle avance.
  useEffect(() => {
    if (!current) return setView(null);
    let alive = true;
    const load = () => api.mission(current.id).then((v) => alive && setView(v), () => {});
    void load();
    const t = setInterval(load, 1500);
    return () => {
      alive = false;
      clearInterval(t);
    };
  }, [current?.id]);
  const active = Object.values(view?.statuses ?? {}).filter(([s]) => s === "working").length;
  const stats = [
    { label: "agents", n: agents.filter((a) => a.enabled).length },
    { label: tr("actifs", "active"), n: active, tone: active ? "text-accent" : "" },
    { label: tr("missions en cours", "missions running"), n: running.length, tone: running.length ? "text-accent" : "" },
    { label: tr("terminées", "completed"), n: missions.filter((m) => m.status === "completed").length },
    { label: tr("en erreur", "failed"), n: missions.filter((m) => m.status === "failed" || m.status === "limit").length },
  ];
  return (
    <div className="h-full overflow-y-auto">
      <div className="mx-auto max-w-6xl space-y-10 px-8 py-9">
        <header className="space-y-5">
          <div className="flex flex-wrap items-center gap-3">
            <h1 className="flex-1 text-2xl font-semibold tracking-tight">{tr("Équipe", "Team")}</h1>
            {running.length > 0 && <Button tone="danger" title={tr("Arrête toutes les missions et toutes les conversations", "Stops all missions and all conversations")} onClick={() => void attempt(() => api.stopEverything())}><OctagonX size={16} /> {tr("Arrêt d'urgence", "Emergency stop")}</Button>}
            <Button onClick={() => edit(blank)}><Plus size={16} /> {tr("Créer un agent", "Create an agent")}</Button>
          </div>
          <dl className="flex flex-wrap gap-x-9 gap-y-2" aria-label={tr("Tableau de bord", "Dashboard")}>
            {stats.map((s) => (
              <div key={s.label} className="flex items-baseline gap-2">
                <dd className={`text-lg font-semibold tabular-nums ${s.tone ?? ""}`}>{s.n}</dd>
                <dt className="text-muted">{s.label}</dt>
              </div>
            ))}
          </dl>
          <Launcher />
        </header>

        <section aria-label="Agents" className="grid grid-cols-[repeat(auto-fill,minmax(225px,1fr))] gap-3">
          {agents.map((a) => (
            <AgentCard key={a.id} agent={a} status={view?.statuses[a.id]?.[0] ?? "idle"} tasks={view?.tasks.filter((t) => t.agent_id === a.id) ?? []} onClick={() => edit(a)} />
          ))}
        </section>

        <section>
          <h2 className="mb-2 text-base font-semibold">Missions</h2>
          <ul className="divide-y divide-line">
            {missions.map((m) => (
              <li key={m.id}>
                <button type="button" onClick={() => void open(m.id)} className="flex w-full items-center gap-4 py-2.5 text-left transition hover:text-accent">
                  <span className="min-w-0 flex-1 truncate">{m.title}</span>
                  <span className={`text-[13px] ${waiting[m.id] ? "text-warn" : missionTone(m.status)}`}>{waiting[m.id] ? tr("Accord demandé", "Approval needed") : missionText[m.status]}</span>
                  <span className="w-28 text-right text-[13px] tabular-nums text-muted">{when(m.created_at)}</span>
                </button>
              </li>
            ))}
          </ul>
          {!missions.length && <p className="text-muted">{tr("Aucune mission pour le moment. Décrivez un objectif ci-dessus pour commencer.", "No missions yet. Describe an objective above to get started.")}</p>}
        </section>
        <SharedMemory />
      </div>
    </div>
  );
}

export function TeamPage() {
  const { loaded, missionId, mission, editing } = useTeam();
  if (!loaded) return null;
  return (
    <div className="relative h-full overflow-hidden">
      {missionId ? mission && <MissionScreen key={missionId} s={mission} /> : <Dashboard />}
      {editing && <AgentEditor key={editing.id || "new"} agent={editing} />}
    </div>
  );
}
