import { create } from "zustand";
import { api } from "../services/api";
import { reduceMission, type MissionState } from "../services/mission";
import type { AgentEvent, Envelope, Profile, TeamEvent, TeamOverview } from "../services/types";
import { useApp } from "./useApp";

interface TeamState extends TeamOverview {
  loaded: boolean;
  missionId: string | null;
  mission: MissionState | null;
  /** Confirmations en attente, par mission. */
  waiting: Record<string, number>;
  editing: Profile | null;

  init: () => Promise<void>;
  refresh: () => Promise<void>;
  open: (id: string) => Promise<void>;
  close: () => void;
  start: (objective: string, workspace: string | null) => Promise<boolean>;
  edit: (p: Profile | null) => void;
  attempt: (f: () => Promise<unknown>) => Promise<boolean>;
}

let started = false;
let queue: [string, AgentEvent | TeamEvent][] | null = null;

export const useTeam = create<TeamState>((set, get) => {
  const attempt = async (f: () => Promise<unknown>) => {
    try {
      await f();
      return true;
    } catch (e) {
      useApp.getState().fail(e);
      return false;
    }
  };

  const receive = ({ conversation_id, event }: Envelope) => {
    const [id, agent = ""] = conversation_id.split(":");
    if (!agent && !event.type.startsWith("team_")) return;
    if (event.type === "team_mission") {
      const { mission } = event;
      const running = mission.status === "running";
      set((s) => {
        const known = s.missions.some((m) => m.id === mission.id);
        return {
          missions: known ? s.missions.map((m) => (m.id === mission.id ? mission : m)) : [mission, ...s.missions],
          running: [...s.running.filter((r) => r !== mission.id), ...(running ? [mission.id] : [])],
          waiting: running ? s.waiting : { ...s.waiting, [mission.id]: 0 },
        };
      });
    }
    if (event.type === "approval_requested" || event.type === "approval_resolved") {
      const by = event.type === "approval_requested" ? 1 : -1;
      set((s) => ({ waiting: { ...s.waiting, [id]: Math.max(0, (s.waiting[id] ?? 0) + by) } }));
    }
    if (id !== get().missionId) return;
    if (queue) queue.push([agent, event]);
    else set((s) => (s.mission ? { mission: reduceMission(s.mission, agent, event) } : {}));
  };

  return {
    loaded: false,
    agents: [],
    missions: [],
    running: [],
    avatars: [],
    tools: [],
    missionId: null,
    mission: null,
    waiting: {},
    editing: null,
    attempt,

    init: async () => {
      if (started) return;
      started = true;
      await attempt(() => api.onEvent(receive));
      await get().refresh();
    },
    refresh: async () => {
      await attempt(async () => set({ ...(await api.team()), loaded: true }));
    },
    open: async (id) => {
      set({ missionId: id, mission: null });
      queue = [];
      const ok = await attempt(async () => {
        const view = await api.mission(id);
        if (get().missionId !== id) return;
        const pending = queue ?? [];
        queue = null;
        const first: MissionState = { ...view, live: {} };
        set((s) => ({
          mission: pending.reduce((m, [agent, e]) => reduceMission(m, agent, e), first),
          waiting: { ...s.waiting, [id]: view.approvals.length },
        }));
      });
      if (!ok && get().missionId === id) get().close();
    },
    close: () => {
      queue = null;
      set({ missionId: null, mission: null });
    },
    start: (objective, workspace) =>
      attempt(async () => {
        const limits = useApp.getState().boot!.settings.team;
        const m = await api.startMission(objective, workspace, limits);
        await get().open(m.id);
      }),
    edit: (editing) => set({ editing }),
  };
});
