import {
  AppWindow, Ban, Brain, Check, ChevronRight, CircleSlash, ExternalLink, Eye, FilePen, FileText, Folder, Globe, Keyboard, ListTodo, LoaderCircle, MousePointerClick, Plug, Search,
  Stethoscope, Terminal, Trash2, X, type LucideIcon,
} from "lucide-react";
import { useState } from "react";
import type { Action } from "../services/types";
import { duration } from "./ui";
import { tr } from "../services/i18n";

const icons: Record<string, LucideIcon> = {
  update_plan: ListTodo, set_workspace: Folder, list_dir: Folder, read_file: FileText, search_files: Search, write_file: FilePen,
  edit_file: FilePen, move_file: FilePen, delete_file: Trash2, analyze_project: Search, create_project: Folder, project_tasks: ListTodo,
  run_command: Terminal, diagnose: Stethoscope, web_search: Globe, fetch_url: Globe, http_request: Plug, open_url: ExternalLink, open_app: AppWindow, window_list: AppWindow, window_look: Eye, window_click: MousePointerClick, window_scroll: MousePointerClick, window_key: Keyboard, window_type: Keyboard, remember: Brain, recall: Brain, forget: Brain,
};

const states = {
  running: { icon: LoaderCircle, text: tr("en cours", "running"), tone: "text-accent animate-spin" },
  ok: { icon: Check, text: tr("réussie", "succeeded"), tone: "text-ok" },
  error: { icon: X, text: tr("échouée", "failed"), tone: "text-danger" },
  denied: { icon: Ban, text: tr("refusée", "refused"), tone: "text-warn" },
  cancelled: { icon: CircleSlash, text: tr("arrêtée", "stopped"), tone: "text-muted" },
};

const decisions = {
  auto: tr("sans confirmation", "without confirmation"), approved: tr("autorisée", "approved"), approved_task: tr("autorisée pour la tâche", "approved for the task"), denied: tr("refusée", "refused"), blocked: tr("bloquée par MOCHI", "blocked by MOCHI"),
};

export function ActionItem({ action, live }: { action: Action; live?: string }) {
  const [open, setOpen] = useState(false);
  const Icon = icons[action.tool] ?? (action.tool.startsWith("mcp__") ? Plug : Terminal);
  const state = states[action.status];
  const output = live ?? action.output;
  const code = "selectable max-h-80 overflow-auto whitespace-pre-wrap break-words rounded-lg border border-line bg-bg p-3 font-mono text-[12.5px] leading-relaxed";
  return (
    <div>
      <button
        type="button"
        aria-expanded={open}
        onClick={() => setOpen(!open)}
        className="group flex w-full items-center gap-2.5 rounded-lg px-2 py-1.5 text-left text-[13.5px] text-muted transition hover:bg-raised hover:text-ink"
      >
        <Icon size={15} className="shrink-0" />
        <span className="min-w-0 flex-1 truncate">{action.label}</span>
        {action.duration_ms >= 1000 && <span className="text-xs tabular-nums">{duration(action.duration_ms)}</span>}
        <state.icon size={15} className={`shrink-0 ${state.tone}`} aria-label={`Action ${state.text}`} />
        <ChevronRight size={14} className={`shrink-0 transition-transform ${open ? "rotate-90" : ""}`} />
      </button>
      {live && !open && <pre className="ml-8 max-h-24 overflow-hidden whitespace-pre-wrap break-words font-mono text-xs text-muted">{live.trimEnd().split("\n").slice(-4).join("\n")}</pre>}
      {open && (
        <div className="mb-2 ml-8 mt-1 space-y-2">
          <p className="text-[12.5px] text-muted">
            {tr("Outil", "Tool")} <span className="font-mono">{action.tool}</span>, {decisions[action.decision]}, {state.text}.
          </p>
          <pre className={code}>{JSON.stringify(action.input, null, 2)}</pre>
          {output && <pre className={code}>{output}</pre>}
        </div>
      )}
    </div>
  );
}
