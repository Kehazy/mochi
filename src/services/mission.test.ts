import { expect, it } from "vitest";
import { layers, links, reduceMission, type MissionState } from "./mission";
import type { Mission, Task, TeamMessage } from "./types";

const task = (id: string, ...depends_on: string[]) => ({ id, depends_on }) as Task;
const mission = { id: "m", status: "running" } as Mission;
const start: MissionState = { mission, running: true, tasks: [], messages: [], artifacts: [], files: [], actions: [], approvals: [], statuses: {}, live: {} };

it("place les tâches selon leurs dépendances", () => {
  const cols = layers([task("T1"), task("T2"), task("T3", "T1", "T2"), task("T4", "T3"), task("T5", "T1")]);
  expect(cols.map((c) => c.map((t) => t.id))).toEqual([["T1", "T2"], ["T3", "T5"], ["T4"]]);
});

it("supporte des dépendances circulaires sans boucler", () => {
  expect(layers([task("T1", "T2"), task("T2", "T1")]).flat()).toHaveLength(2);
});

it("compte les échanges entre agents, dans les deux sens", () => {
  const m = (sender: string, recipient: string) => ({ sender, recipient }) as TeamMessage;
  expect(links([m("dev", "test"), m("test", "dev"), m("user", "dev"), m("dev", "all")], ["dev", "test"])).toEqual([{ a: "dev", b: "test", n: 2 }]);
});

it("suit chaque agent séparément et nettoie à la fin", () => {
  let s = reduceMission(start, "dev", { type: "text_delta", text: "a" });
  s = reduceMission(s, "test", { type: "phase", phase: "tool", detail: "Lire" });
  expect([s.live.dev.text, s.live.test.detail]).toEqual(["a", "Lire"]);
  s = reduceMission(s, "", { type: "team_member", agent_id: "dev", status: "waiting", detail: "" });
  expect(s.live.dev.text).toBe("");
  s = reduceMission(s, "", { type: "team_mission", mission: { ...mission, status: "completed" } });
  expect([s.running, s.live]).toEqual([false, {}]);
});
