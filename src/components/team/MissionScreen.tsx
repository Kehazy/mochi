import { ArrowLeft, OctagonX, Play, Trash2 } from "lucide-react";
import { AnimatePresence } from "motion/react";
import { useEffect, useMemo, useState } from "react";
import { useTeam } from "../../hooks/useTeam";
import { api } from "../../services/api";
import type { MissionState } from "../../services/mission";
import type { Mission, Profile } from "../../services/types";
import { ActionItem } from "../ActionItem";
import { ApprovalCard } from "../ApprovalCard";
import { Markdown } from "../Markdown";
import { Mochi } from "../Mochi";
import { Button, duration, folderName, IconButton } from "../ui";
import { moodFor, StatusLine, taskText } from "./AgentCard";
import { Feed } from "./Feed";
import { Workflow } from "./Workflow";
import { Workspace } from "./Workspace";
import { locale, tr } from "../../services/i18n";

export const missionText: Record<Mission["status"], string> = {
  running: tr("En cours", "Running"), completed: tr("Terminée", "Completed"), failed: tr("Échouée", "Failed"), cancelled: tr("Arrêtée", "Stopped"), limit: tr("Limite atteinte", "Limit reached"), interrupted: tr("Interrompue", "Interrupted"),
};
export const missionTone = (s: Mission["status"]) =>
  s === "completed" ? "text-ok" : s === "failed" || s === "limit" ? "text-danger" : s === "running" ? "text-accent" : "text-muted";

const tabs = { feed: tr("Échanges", "Messages"), workflow: "Workflow", workspace: tr("Espace partagé", "Shared space"), actions: "Actions" };
const compact = (n: number) => n.toLocaleString(locale(), { notation: "compact", maximumFractionDigits: 1 });

function Panel({ s, agents }: { s: MissionState; agents: Map<string, Profile> }) {
  const { mission, tasks } = s;
  const [now, setNow] = useState(Date.now());
  useEffect(() => {
    if (!s.running) return;
    const t = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(t);
  }, [s.running]);
  const elapsed = (mission.finished_at ? Date.parse(mission.finished_at) : now) - Date.parse(mission.created_at);
  const used = mission.input_tokens + mission.output_tokens;
  const part = Math.min(1, used / mission.limits.max_tokens);
  return (
    <aside aria-label="Mission" className="h-full space-y-7 overflow-y-auto px-5 py-5">
      <section>
        <h2 className="mb-1.5 font-semibold">{tr("Objectif", "Objective")}</h2>
        <p className="selectable line-clamp-[8] whitespace-pre-wrap break-words text-[13.5px] text-muted" title={mission.objective}>{mission.objective}</p>
        {mission.workspace && <p className="mt-2 truncate text-[13px]" title={mission.workspace}>{tr("Dossier", "Folder")} {folderName(mission.workspace)}</p>}
      </section>
      <section className="space-y-3 text-[13px]">
        <div>
          <div className="flex justify-between gap-3">
            <span className="text-muted">{tr("Jetons", "Tokens")}</span>
            <span className="tabular-nums">{compact(used)} {tr("sur", "of")} {compact(mission.limits.max_tokens)}</span>
          </div>
          <div className="mt-1.5 h-1 overflow-hidden rounded-full bg-line">
            <div className={`h-full origin-left rounded-full transition-transform ${part > 0.85 ? "bg-warn" : "bg-muted"}`} style={{ transform: `scaleX(${part})` }} />
          </div>
        </div>
        <div className="flex justify-between">
          <span className="text-muted">{tr("Durée", "Duration")}</span>
          <span className="tabular-nums">{duration(Math.max(1000, Math.round(elapsed / 1000) * 1000)).replace(",0", "")}</span>
        </div>
      </section>
      <section>
        <h2 className="mb-2.5 flex items-baseline justify-between font-semibold">
          {tr("Tâches", "Tasks")} <span className="text-[13px] font-normal tabular-nums text-muted">{tasks.filter((t) => t.status === "done").length} {tr("sur", "of")} {tasks.length}</span>
        </h2>
        <ul className="space-y-2.5">
          {tasks.map((t) => {
            const a = agents.get(t.agent_id);
            return (
              <li key={t.id}>
                <details>
                  <summary className="flex list-none items-start gap-2.5 rounded-lg">
                    {a && <Mochi size={22} color={a.color} avatar={a.avatar} mood={t.status === "running" ? "thinking" : t.status === "failed" ? "failed" : "idle"} />}
                    <span className="min-w-0 flex-1">
                      <span className={`block text-[13.5px] ${t.status === "cancelled" ? "text-muted line-through" : ""}`}>{t.title}</span>
                      <span className="block text-xs text-muted">
                        {a?.name}, <span className={t.status === "failed" ? "text-danger" : t.status === "done" ? "text-ok" : ""}>{taskText[t.status]}</span>
                        {t.attempts > 1 && tr(`, ${t.attempts} tentatives`, `, ${t.attempts} attempts`)}
                      </span>
                    </span>
                  </summary>
                  <div className="ml-8 mt-2 space-y-2 text-[13px]">
                    <p className="selectable whitespace-pre-wrap break-words text-muted">{t.description}</p>
                    {t.result && <Markdown text={t.result} />}
                  </div>
                </details>
              </li>
            );
          })}
          {!tasks.length && <li className="text-[13px] text-muted">{tr("Aucune tâche.", "No tasks.")}</li>}
        </ul>
      </section>
    </aside>
  );
}

export function MissionScreen({ s }: { s: MissionState }) {
  const { close, attempt, refresh, edit, open } = useTeam();
  const [busy, setBusy] = useState(false);
  const [tab, setTab] = useState<keyof typeof tabs>("feed");
  const [ask, setAsk] = useState(false);
  const { mission } = s;
  const agents = useMemo(() => new Map(mission.members.map((m) => [m.id, m])), [mission.members]);
  const agentOf = (conversation: string) => agents.get(conversation.split(":")[1]);
  const approval = s.approvals[0];
  const asker = approval && agentOf(approval.conversation_id);
  return (
    <div className="flex h-full flex-col">
      <header className="flex shrink-0 items-center gap-3 border-b border-line py-3 pl-3 pr-5">
        <IconButton label={tr("Retour à l'équipe", "Back to the team")} onClick={close}><ArrowLeft size={18} /></IconButton>
        <div className="min-w-0 flex-1">
          <h1 className="truncate font-semibold">{mission.title}</h1>
          <p className={`text-[13px] ${missionTone(mission.status)}`}>{missionText[mission.status]}</p>
        </div>
        {s.running ? (
          <Button tone="danger" onClick={() => void attempt(() => api.stopMission(mission.id))}><OctagonX size={16} /> {tr("Arrêter la mission", "Stop mission")}</Button>
        ) : ask ? (
          <>
            <span className="text-[13px]">{tr("Supprimer la mission et son historique ?", "Delete the mission and its history?")}</span>
            <Button
              tone="danger"
              onClick={() =>
                void attempt(async () => {
                  await api.deleteMission(mission.id);
                  close();
                  await refresh();
                })
              }
            >
              {tr("Supprimer", "Delete")}
            </Button>
            <Button onClick={() => setAsk(false)}>{tr("Garder", "Keep")}</Button>
          </>
        ) : (
          <>
            {mission.status !== "completed" && (
              <Button
                tone="primary"
                disabled={busy}
                title={tr("Garde ce qui est terminé et relance le reste", "Keeps what is completed and restarts the rest")}
                onClick={async () => {
                  setBusy(true);
                  await attempt(async () => {
                    await api.resumeMission(mission.id);
                    await open(mission.id);
                  });
                  setBusy(false);
                }}
              >
                <Play size={16} /> {tr("Reprendre la mission", "Resume mission")}
              </Button>
            )}
            <IconButton label={tr("Supprimer la mission", "Delete mission")} onClick={() => setAsk(true)}><Trash2 size={16} /></IconButton>
          </>
        )}
      </header>

      <div className="grid shrink-0 grid-cols-[repeat(auto-fill,minmax(150px,1fr))] gap-x-1 border-b border-line px-4 py-2.5">
        {mission.members.map((m) => {
          const status = s.statuses[m.id]?.[0] ?? "idle";
          return (
            <button key={m.id} type="button" title={m.specialty} onClick={() => edit(useTeam.getState().agents.find((a) => a.id === m.id) ?? null)} className="flex min-w-0 items-center gap-2 rounded-xl px-2 py-1.5 text-left transition hover:bg-raised">
              <Mochi size={32} color={m.color} avatar={m.avatar} mood={moodFor(status, s.live[m.id])} />
              <span className="min-w-0">
                <span className="block truncate text-[13.5px] font-medium">{m.name}</span>
                <StatusLine status={status} live={s.live[m.id]} />
              </span>
            </button>
          );
        })}
      </div>

      <div className="flex min-h-0 flex-1">
        <div className="flex min-w-0 flex-1 flex-col">
          {!s.running && mission.result && (
            <section aria-label={tr("Résultat", "Result")} className="max-h-[45%] shrink-0 overflow-y-auto border-b border-line bg-panel px-6 py-5">
              <h2 className="mb-2 font-semibold">{tr("Résultat", "Result")}</h2>
              <div className="max-w-3xl"><Markdown text={mission.result} /></div>
            </section>
          )}
          <div role="tablist" className="flex shrink-0 gap-6 border-b border-line px-6 pt-3">
            {(Object.keys(tabs) as (keyof typeof tabs)[]).map((t) => (
              <button key={t} type="button" role="tab" aria-selected={tab === t} onClick={() => setTab(t)} className={`-mb-px border-b-2 pb-2 transition ${tab === t ? "border-accent font-medium" : "border-transparent text-muted hover:text-ink"}`}>
                {tabs[t]}
              </button>
            ))}
          </div>
          <div role="tabpanel" className={`min-h-0 flex-1 ${tab === "workflow" || tab === "actions" ? "overflow-y-auto" : ""}`}>
            {tab === "feed" && <Feed s={s} />}
            {tab === "workflow" && <Workflow s={s} />}
            {tab === "workspace" && <Workspace s={s} />}
            {tab === "actions" && (
              <div className="px-5 py-4">
                {s.actions.map((a) => {
                  const m = agentOf(a.conversation_id);
                  return (
                    <div key={a.id} className="flex items-start gap-2.5">
                      {m && <span className="pt-1.5" title={m.name}><Mochi size={22} color={m.color} avatar={m.avatar} /></span>}
                      <div className="min-w-0 flex-1"><ActionItem action={a} /></div>
                    </div>
                  );
                })}
                {!s.actions.length && <p className="text-muted">{tr("Aucune action.", "No actions.")}</p>}
              </div>
            )}
          </div>
          <AnimatePresence mode="popLayout">
            {approval && (
              <div key={approval.id} className="shrink-0 px-6 pb-5">
                <ApprovalCard
                  approval={approval}
                  from={
                    <p className="mb-3 flex items-center gap-2.5 text-[13.5px]">
                      {asker && <Mochi size={26} color={asker.color} avatar={asker.avatar} mood="waiting" />}
                      <span><span className="font-semibold">{asker?.name}</span> {tr("demande votre accord", "asks for your approval")}</span>
                      {s.approvals.length > 1 && <span className="ml-auto text-muted">{tr(`${s.approvals.length - 1} autre${s.approvals.length > 2 ? "s" : ""} en attente`, `${s.approvals.length - 1} more waiting`)}</span>}
                    </p>
                  }
                />
              </div>
            )}
          </AnimatePresence>
        </div>
        <div className="hidden w-72 shrink-0 border-l border-line bg-panel min-[1100px]:block xl:w-80"><Panel s={s} agents={agents} /></div>
      </div>
    </div>
  );
}
