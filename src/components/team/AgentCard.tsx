import { useApp } from "../../hooks/useApp";
import type { Live } from "../../services/mission";
import type { MemberStatus, Profile, Task } from "../../services/types";
import { Mochi, type Mood } from "../Mochi";
import { tr } from "../../services/i18n";

export const taskText: Record<Task["status"], string> = { pending: tr("à venir", "upcoming"), running: tr("en cours", "running"), done: tr("terminée", "completed"), failed: tr("échouée", "failed"), cancelled: tr("annulée", "cancelled"), interrupted: tr("interrompue", "interrupted") };

const statusText: Record<MemberStatus, string> = {
  idle: tr("Disponible", "Available"),
  queued: tr("En file d'attente", "Queued"),
  working: tr("Au travail", "Working"),
  waiting: tr("Attend une réponse", "Waiting for a reply"),
  error: tr("En erreur", "Error"),
};

const moods: Record<MemberStatus, Mood> = { idle: "idle", queued: "idle", working: "working", waiting: "waiting", error: "failed" };
const dots: Record<MemberStatus, string> = {
  idle: "bg-muted/60",
  queued: "bg-muted",
  working: "bg-accent animate-pulse",
  waiting: "bg-warn",
  error: "bg-danger",
};

export function moodFor(status: MemberStatus, live?: Live): Mood {
  if (live?.phase === "approval") return "waiting";
  return status === "working" && live?.phase !== "tool" ? "thinking" : moods[status];
}

export function StatusLine({ status, live }: { status: MemberStatus; live?: Live }) {
  const approval = live?.phase === "approval";
  return (
    <span className="flex min-w-0 items-center gap-2 text-[13px] text-muted">
      <span className={`size-2 shrink-0 rounded-full ${approval ? "animate-pulse bg-warn" : dots[status]}`} />
      <span className="truncate">{approval ? tr("Demande votre accord", "Needs your approval") : (status === "working" && live?.phase === "tool" && live.detail) || statusText[status]}</span>
    </span>
  );
}

interface Props {
  agent: Profile;
  status: MemberStatus;
  tasks: Task[];
  onClick: () => void;
}

export function AgentCard({ agent, status, tasks, onClick }: Props) {
  const { settings, providers } = useApp((s) => s.boot!);
  // Modèle réellement utilisé, réglages généraux compris.
  const provider = agent.provider || settings.provider;
  const model = (agent.provider && agent.model) || settings.models[provider] || tr("aucun modèle", "no model");
  const closed = tasks.filter((t) => t.status === "done").length;
  const current = tasks.find((t) => t.status === "running");
  return (
    <button
      type="button"
      onClick={onClick}
      aria-label={`${agent.name}, ${agent.specialty}`}
      className={`flex min-w-0 flex-col rounded-2xl border border-line bg-panel p-4 text-left transition hover:border-muted/60 ${agent.enabled ? "" : "opacity-55"}`}
    >
      <span className="flex w-full items-center gap-3.5">
        <Mochi size={48} color={agent.color} avatar={agent.avatar} mood={moodFor(agent.enabled ? status : "idle")} />
        <span className="min-w-0">
          <span className="block truncate font-semibold">{agent.name}</span>
          <span className="line-clamp-2 text-[13px] leading-snug text-muted">{agent.specialty}</span>
        </span>
      </span>
      <span className="mt-3.5 block w-full truncate text-[13px]" title={providers.find((p) => p.id === provider)?.name}>
        {model}
      </span>
      <span className="mt-1 flex h-6 items-center">
        {agent.enabled ? <StatusLine status={status} /> : <span className="text-[13px] text-muted">{tr("Désactivé", "Disabled")}</span>}
      </span>
      {tasks.length > 0 && (
        <span className="mt-2 block w-full border-t border-line pt-3">
          <span className="flex justify-between gap-3 text-[13px]">
            <span className="truncate">{current?.title ?? tr("Tâches rendues", "Tasks handed in")}</span>
            <span className="tabular-nums text-muted">{closed}/{tasks.length}</span>
          </span>
          <span className="mt-2 block h-1 overflow-hidden rounded-full bg-line">
            <span className="block h-full origin-left rounded-full transition-transform duration-500" style={{ background: agent.color, transform: `scaleX(${closed / tasks.length})` }} />
          </span>
        </span>
      )}
    </button>
  );
}
