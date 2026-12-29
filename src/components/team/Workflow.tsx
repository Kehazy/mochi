import { useMemo } from "react";
import { layers, links, type MissionState } from "../../services/mission";
import type { Profile, Task } from "../../services/types";
import { Mochi } from "../Mochi";
import { moodFor, taskText } from "./AgentCard";
import { tr } from "../../services/i18n";

const W = 190, H = 84, GX = 40, GY = 18;

const edge: Record<Task["status"], string> = {
  pending: "border-line", running: "border-accent", done: "border-ok/50", failed: "border-danger/70", cancelled: "border-line opacity-55", interrupted: "border-warn/60",
};

function Graph({ s, agents }: { s: MissionState; agents: Map<string, Profile> }) {
  const cols = useMemo(() => layers(s.tasks), [s.tasks]);
  const at = new Map<string, { x: number; y: number }>();
  const height = Math.max(...cols.map((c) => c.length)) * (H + GY) - GY;
  cols.forEach((c, i) => {
    const top = (height - (c.length * (H + GY) - GY)) / 2;
    c.forEach((t, j) => at.set(t.id, { x: i * (W + GX), y: top + j * (H + GY) }));
  });
  const width = cols.length * (W + GX) - GX;
  return (
    <div className="overflow-x-auto pb-2">
      <div className="relative" style={{ width, height }}>
        <svg className="absolute inset-0 overflow-visible" width={width} height={height} aria-hidden="true">
          {s.tasks.flatMap((t) =>
            t.depends_on.map((d) => {
              const a = at.get(d), b = at.get(t.id);
              if (!a || !b) return null;
              const [x1, y1, x2, y2] = [a.x + W, a.y + H / 2, b.x, b.y + H / 2];
              const ready = s.tasks.find((x) => x.id === d)?.status === "done";
              return (
                <path key={`${d}-${t.id}`} d={`M${x1} ${y1}C${x1 + GX / 2} ${y1} ${x2 - GX / 2} ${y2} ${x2} ${y2}`} fill="none" stroke={ready ? "var(--ok)" : "var(--muted)"} strokeOpacity={ready ? 0.7 : 0.5} strokeWidth="2" strokeDasharray={ready ? undefined : "5 5"} />
              );
            }),
          )}
        </svg>
        {s.tasks.map((t) => {
          const p = at.get(t.id)!;
          const a = agents.get(t.agent_id);
          return (
            <div key={t.id} title={t.description} className={`absolute flex flex-col justify-between rounded-xl border bg-panel px-3 py-2.5 transition-colors ${edge[t.status]}`} style={{ left: p.x, top: p.y, width: W, height: H }}>
              <span className="line-clamp-2 text-[13.5px] font-medium leading-snug">{t.title}</span>
              <span className="flex items-center gap-2 text-[12.5px] text-muted">
                {a && <Mochi size={18} color={a.color} avatar={a.avatar} mood={t.status === "running" ? "thinking" : "idle"} />}
                <span className="min-w-0 flex-1 truncate">{a?.name}</span>
                <span className={t.status === "failed" ? "text-danger" : t.status === "done" ? "text-ok" : ""}>{taskText[t.status]}</span>
              </span>
            </div>
          );
        })}
      </div>
    </div>
  );
}

function Network({ s }: { s: MissionState }) {
  const members = s.mission.members;
  const at = new Map(
    members.map((m, i) => {
      const a = (i / members.length) * 2 * Math.PI - Math.PI / 2;
      return [m.id, { x: 310 + 235 * Math.cos(a), y: 165 + 118 * Math.sin(a) }];
    }),
  );
  const pairs = links(s.messages, members.map((m) => m.id));
  const last = s.messages.at(-1);
  const name = (id: string) => members.find((m) => m.id === id)?.name;
  return (
    <svg viewBox="0 0 620 350" className="w-full max-w-2xl" role="img" aria-label={`${tr("Échanges :", "Messages:")} ${pairs.map((p) => `${name(p.a)} ${tr("et", "and")} ${name(p.b)}, ${p.n}`).join(" ; ") || tr("aucun", "none")}`}>
      {pairs.map(({ a, b, n }) => {
        const p = at.get(a)!, q = at.get(b)!;
        const fresh = s.running && last && [last.sender, last.recipient].sort().join() === `${a},${b}`;
        const x = (p.x + q.x) / 2, y = (p.y + q.y) / 2;
        return (
          <g key={`${a}-${b}`}>
            <line x1={p.x} y1={p.y} x2={q.x} y2={q.y} stroke={fresh ? "var(--accent)" : "var(--muted)"} strokeOpacity={fresh ? 1 : 0.45} strokeWidth={Math.min(1.5 + n * 0.6, 6)} strokeLinecap="round" />
            <circle cx={x} cy={y} r="11" fill="var(--raised)" stroke="var(--line)" />
            <text x={x} y={y + 4} textAnchor="middle" fontSize="11.5" fill="var(--ink)">{n}</text>
          </g>
        );
      })}
      {members.map((m) => {
        const p = at.get(m.id)!;
        const joined = m.manager || pairs.some((l) => l.a === m.id || l.b === m.id);
        return (
          <g key={m.id} opacity={joined ? 1 : 0.45}>
            <circle cx={p.x} cy={p.y} r="31" fill="var(--bg)" />
            <foreignObject x={p.x - 24} y={p.y - 25} width="48" height="48" style={{ overflow: "visible" }}>
              <Mochi size={48} color={m.color} avatar={m.avatar} mood={moodFor(s.statuses[m.id]?.[0] ?? "idle", s.live[m.id])} />
            </foreignObject>
            <text x={p.x} y={p.y + 40} textAnchor="middle" fontSize="13" fill="var(--ink)">{m.name}</text>
          </g>
        );
      })}
    </svg>
  );
}

export function Workflow({ s }: { s: MissionState }) {
  const agents = useMemo(() => new Map(s.mission.members.map((m) => [m.id, m])), [s.mission.members]);
  return (
    <div className="space-y-10 px-6 py-6">
      <section>
        <h2 className="mb-4 font-semibold">{tr("Tâches et dépendances", "Tasks and dependencies")}</h2>
        {s.tasks.length ? <Graph s={s} agents={agents} /> : <p className="text-muted">{s.running ? tr("Le Manager prépare la répartition du travail.", "The Manager is planning how to distribute the work.") : tr("Aucune tâche n'a été créée.", "No tasks were created.")}</p>}
      </section>
      <section>
        <h2 className="mb-2 font-semibold">{tr("Échanges entre agents", "Messages between agents")}</h2>
        <Network s={s} />
      </section>
    </div>
  );
}
