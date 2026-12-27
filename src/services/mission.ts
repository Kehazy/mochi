import type { AgentEvent, MissionView, Phase, Task, TeamEvent, TeamMessage } from "./types";

/** Travail en cours d'un agent, diffusé en direct. */
export interface Live {
  phase: Phase | null;
  detail: string;
  text: string;
}

export interface MissionState extends MissionView {
  live: Record<string, Live>;
}

const idle: Live = { phase: null, detail: "", text: "" };

const put = <T,>(list: T[], item: T, same: (a: T) => boolean) => {
  const i = list.findIndex(same);
  return i < 0 ? [...list, item] : list.with(i, item);
};

/** `agent` est vide pour un évènement de la mission elle-même. */
export function reduceMission(s: MissionState, agent: string, e: AgentEvent | TeamEvent): MissionState {
  const live = (patch: Partial<Live>) => ({ ...s, live: { ...s.live, [agent]: { ...(s.live[agent] ?? idle), ...patch } } });
  switch (e.type) {
    case "team_mission": {
      const running = e.mission.status === "running";
      return { ...s, mission: e.mission, running, ...(running ? {} : { live: {}, approvals: [] }) };
    }
    case "team_task":
      return { ...s, tasks: put(s.tasks, e.task, (t) => t.id === e.task.id) };
    case "team_message":
      return { ...s, messages: put(s.messages, e.message, (m) => m.id === e.message.id) };
    case "team_member": {
      const next = { ...s, statuses: { ...s.statuses, [e.agent_id]: [e.status, e.detail] as MissionView["statuses"][string] } };
      return e.status === "working" ? next : { ...next, live: { ...s.live, [e.agent_id]: idle } };
    }
    case "team_artifact":
      return { ...s, artifacts: put(s.artifacts, e.artifact, (a) => a.name === e.artifact.name) };
    case "team_file":
      return { ...s, files: put(s.files, e.file, (f) => f.path === e.file.path && f.version === e.file.version) };
    case "phase":
      return live({ phase: e.phase, detail: e.detail });
    case "text_delta":
      return live({ text: ((s.live[agent]?.text ?? "") + e.text).slice(-400) });
    case "stream_reset":
    case "message":
      return live({ text: "" });
    case "action":
      return { ...s, actions: put(s.actions, e.action, (a) => a.id === e.action.id) };
    case "approval_requested":
      return { ...s, approvals: put(s.approvals, e.approval, (a) => a.id === e.approval.id) };
    case "approval_resolved":
      return { ...s, approvals: s.approvals.filter((a) => a.id !== e.approval_id) };
    default:
      return s;
  }
}

/** Colonne de chaque tâche : une de plus que la plus tardive de ses dépendances. */
export function layers(tasks: Task[]): Task[][] {
  const depth = new Map<string, number>();
  const byId = new Map(tasks.map((t) => [t.id, t]));
  const of = (t: Task, path: string[]): number => {
    const known = depth.get(t.id);
    if (known !== undefined) return known;
    const deps = t.depends_on.map((d) => byId.get(d)).filter((d): d is Task => !!d && !path.includes(d.id));
    const d = deps.length ? 1 + Math.max(...deps.map((x) => of(x, [...path, t.id]))) : 0;
    depth.set(t.id, d);
    return d;
  };
  const out: Task[][] = [];
  for (const t of tasks) (out[of(t, [])] ??= []).push(t);
  return out;
}

/** Nombre de messages échangés par paire d'agents. */
export function links(messages: TeamMessage[], members: string[]) {
  const count = new Map<string, { a: string; b: string; n: number }>();
  for (const m of messages) {
    if (!members.includes(m.sender) || !members.includes(m.recipient)) continue;
    const [a, b] = [m.sender, m.recipient].sort();
    const link = count.get(`${a}|${b}`) ?? { a, b, n: 0 };
    count.set(`${a}|${b}`, { ...link, n: link.n + 1 });
  }
  return [...count.values()];
}
