import type { Action, AgentEvent, Detail, Effect, Phase } from "./types";

/** Conversation ouverte : données enregistrées, plus ce qui est en cours de diffusion. */
export interface Session extends Detail {
  phase: Phase | null;
  phaseDetail: string;
  liveText: string;
  liveThinking: string;
  outputs: Record<string, string>;
  notice: string;
}

export function toSession(d: Detail): Session {
  return {
    ...d,
    phase: d.running ? (d.approvals.length ? "approval" : "thinking") : null,
    phaseDetail: "",
    liveText: "",
    liveThinking: "",
    outputs: {},
    notice: "",
  };
}

function upsert<T extends { id: string }>(list: T[], item: T): T[] {
  const i = list.findIndex((x) => x.id === item.id);
  return i < 0 ? [...list, item] : list.with(i, item);
}

const MAX_LIVE_OUTPUT = 20_000;

export function reduce(s: Session, e: AgentEvent): Session {
  switch (e.type) {
    case "run_started": {
      const open = s.conversation.plan?.steps.some((p) => p.status === "pending" || p.status === "in_progress");
      return {
        ...s,
        running: true,
        phase: "thinking",
        phaseDetail: "",
        notice: "",
        runs: upsert(s.runs, e.run),
        conversation: open ? s.conversation : { ...s.conversation, plan: null },
      };
    }
    case "phase":
      return { ...s, phase: e.phase, phaseDetail: e.detail, notice: e.phase === "writing" ? "" : s.notice };
    case "text_delta":
      return { ...s, liveText: s.liveText + e.text };
    case "thinking_delta":
      return { ...s, liveThinking: s.liveThinking + e.text };
    case "stream_reset":
      return { ...s, liveText: "", liveThinking: "" };
    case "message":
      return { ...s, messages: upsert(s.messages, e.message), liveText: "", liveThinking: "" };
    case "plan":
      return { ...s, conversation: { ...s.conversation, plan: e.plan } };
    case "action": {
      const { [e.action.id]: _, ...rest } = s.outputs;
      return { ...s, actions: upsert(s.actions, e.action), outputs: e.action.status === "running" ? s.outputs : rest };
    }
    case "action_output": {
      const text = ((s.outputs[e.action_id] ?? "") + e.chunk).slice(-MAX_LIVE_OUTPUT);
      return { ...s, outputs: { ...s.outputs, [e.action_id]: text } };
    }
    case "approval_requested":
      return { ...s, phase: "approval", approvals: upsert(s.approvals, e.approval) };
    case "approval_resolved":
      return { ...s, approvals: s.approvals.filter((a) => a.id !== e.approval_id) };
    case "notice":
      return { ...s, notice: e.text };
    case "workspace":
      return { ...s, conversation: { ...s.conversation, workspace: e.path } };
    case "run_finished":
      return {
        ...s,
        running: false,
        phase: null,
        phaseDetail: "",
        liveText: "",
        liveThinking: "",
        notice: "",
        approvals: [],
        runs: upsert(s.runs, e.run),
      };
    // Traité par useApp : une conversation ouverte ne change pas.
    case "learned":
      return s;
  }
}

/** Bilan des actions réellement exécutées, tiré du journal et non du texte du modèle. */
export function summarize(actions: Action[]) {
  const files = new Map<string, { path: string; state: "created" | "modified" | "trashed"; added: number; removed: number }>();
  const other: Exclude<Effect, { path: string }>[] = [];
  for (const e of actions.flatMap((a) => a.effects)) {
    switch (e.kind) {
      case "file_created":
        files.set(e.path, { path: e.path, state: "created", added: 0, removed: 0 });
        break;
      case "file_modified": {
        const f = files.get(e.path);
        const created = f?.state === "created";
        files.set(e.path, {
          path: e.path,
          state: created ? "created" : "modified",
          added: created ? 0 : (f?.added ?? 0) + e.added,
          removed: created ? 0 : (f?.removed ?? 0) + e.removed,
        });
        break;
      }
      case "file_deleted":
        files.set(e.path, { path: e.path, state: "trashed", added: 0, removed: 0 });
        break;
      default:
        other.push(e);
    }
  }
  return {
    files: [...files.values()],
    other,
    failed: actions.filter((a) => a.status === "error").length,
    denied: actions.filter((a) => a.status === "denied").length,
  };
}
