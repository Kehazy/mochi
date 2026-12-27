import { describe, expect, it } from "vitest";
import { reduce, summarize, toSession } from "./session";
import type { Action, AgentEvent, Detail, Run } from "./types";

const run: Run = { id: "r", conversation_id: "c", status: "running", error: null, input_tokens: 0, output_tokens: 0, started_at: "", finished_at: null };
const detail: Detail = {
  conversation: { id: "c", title: "t", workspace: null, plan: null, created_at: "", updated_at: "" },
  messages: [], runs: [], actions: [], approvals: [], running: false, tasks: [],
};
const action = (over: Partial<Action>): Action => ({
  id: "a", conversation_id: "c", run_id: "r", tool_use_id: "u", tool: "run_command", label: "x", input: {}, risk: "sensitive",
  decision: "auto", status: "running", output: "", effects: [], duration_ms: 0, created_at: "", ...over,
});
const play = (...events: AgentEvent[]) => events.reduce(reduce, toSession(detail));

describe("reduce", () => {
  it("remplace le texte diffusé par le message enregistré", () => {
    const live = play({ type: "run_started", run }, { type: "text_delta", text: "Bon" }, { type: "text_delta", text: "jour" });
    expect(live.liveText).toBe("Bonjour");
    const message = { id: "m", conversation_id: "c", run_id: "r", seq: 1, role: "assistant" as const, blocks: [], created_at: "" };
    const saved = reduce(reduce(live, { type: "message", message }), { type: "message", message });
    expect(saved.liveText).toBe("");
    expect(saved.messages).toHaveLength(1);
  });

  it("met une action à jour sans la dupliquer", () => {
    const s = play({ type: "action", action: action({}) }, { type: "action_output", action_id: "a", chunk: "ligne" });
    expect(s.outputs.a).toBe("ligne");
    const end = reduce(s, { type: "action", action: action({ status: "ok", output: "ligne" }) });
    expect(end.actions).toHaveLength(1);
    expect(end.outputs.a).toBeUndefined();
  });

  it("nettoie l'état à la fin d'une tâche", () => {
    const s = play({ type: "run_started", run }, { type: "text_delta", text: "x" }, { type: "run_finished", run: { ...run, status: "cancelled" } });
    expect([s.running, s.phase, s.liveText, s.runs.length]).toEqual([false, null, "", 1]);
  });
});

it("résume les effets par fichier", () => {
  const r = summarize([
    action({ status: "ok", effects: [{ kind: "file_created", path: "a" }, { kind: "file_modified", path: "a", added: 1, removed: 0 }] }),
    action({ status: "ok", effects: [{ kind: "file_modified", path: "b", added: 1, removed: 2 }] }),
    action({ status: "error", effects: [{ kind: "file_modified", path: "b", added: 1, removed: 0 }, { kind: "command", command: "x", exit_code: 1 }] }),
    action({ status: "denied" }),
  ]);
  expect(r.files).toEqual([
    { path: "a", state: "created", added: 0, removed: 0 },
    { path: "b", state: "modified", added: 2, removed: 2 },
  ]);
  expect([r.other.length, r.failed, r.denied]).toEqual([1, 1, 1]);
});
