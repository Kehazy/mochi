export type Policy = "strict" | "standard" | "auto";

export interface Connector {
  id: string;
  name: string;
  base_url: string;
  description: string;
  auth_header: string;
  auth_prefix: string;
}

export interface McpServer {
  id: string;
  name: string;
  enabled: boolean;
  /** Commande à lancer, vide pour un serveur distant. */
  command: string;
  url: string;
  secret_env: string;
}

export interface McpTool {
  name: string;
  description: string;
  read_only: boolean;
}

export interface Settings {
  provider: string;
  models: Record<string, string>;
  base_urls: Record<string, string>;
  effort: "auto" | "low" | "medium" | "high";
  max_steps: number;
  context_tokens: number;
  ollama_num_ctx: number;
  command_timeout_secs: number;
  memory_enabled: boolean;
  self_review: boolean;
  search_engine: "duckduckgo" | "brave" | "tavily";
  plugins: Record<string, { enabled: boolean; policy: Policy }>;
  connectors: Connector[];
  mcp_servers: McpServer[];
  theme: "dark" | "light";
  language: "auto" | "fr" | "en";
  notifications: boolean;
  check_updates: boolean;
  team: TeamLimits;
}

export interface TeamLimits {
  max_tokens: number;
  max_minutes: number;
  max_parallel: number;
}

export interface ProviderInfo {
  id: string;
  name: string;
  base_url: string;
  needs_key: boolean;
  key_url: string;
  default_model: string;
}

export interface PluginInfo {
  id: string;
  name: string;
  description: string;
  core: boolean;
  tools: string[];
  settings: { enabled: boolean; policy: Policy };
}

export interface UpdateInfo {
  version: string;
  notes: string;
}

export interface Bootstrap {
  /** Cette version peut se mettre à jour toute seule. */
  updates: boolean;
  os: "Windows" | "macOS" | "Linux";
  /** Langue affichée, une fois `auto` résolu. */
  language: "fr" | "en";
  version: string;
  settings: Settings;
  providers: ProviderInfo[];
  plugins: PluginInfo[];
  secrets: Record<string, boolean>;
}

export type StepStatus = "pending" | "in_progress" | "done" | "failed" | "skipped";

export interface Plan {
  objective: string;
  steps: { title: string; status: StepStatus; priority: "high" | "normal" | "low"; note?: string }[];
}

export interface Conversation {
  id: string;
  title: string;
  workspace: string | null;
  plan: Plan | null;
  created_at: string;
  updated_at: string;
}

/** Image envoyée au modèle, en base64. */
export interface Picture {
  media_type: string;
  data: string;
}

export type Block =
  | { type: "text"; text: string }
  | ({ type: "image" } & Picture)
  | { type: "context"; text: string }
  | { type: "opaque"; provider: string; raw: unknown; summary: string }
  | { type: "tool_use"; id: string; name: string; input: Record<string, unknown> }
  | { type: "tool_result"; tool_use_id: string; name: string; content: string; is_error: boolean };

export interface Message {
  id: string;
  conversation_id: string;
  run_id: string | null;
  seq: number;
  role: "user" | "assistant";
  blocks: Block[];
  created_at: string;
}

export interface Run {
  id: string;
  conversation_id: string;
  status: "running" | "completed" | "cancelled" | "failed" | "limit" | "interrupted";
  error: string | null;
  input_tokens: number;
  output_tokens: number;
  started_at: string;
  finished_at: string | null;
}

export type Effect =
  | { kind: "file_created"; path: string }
  | { kind: "file_modified"; path: string; added: number; removed: number }
  | { kind: "file_deleted"; path: string }
  | { kind: "file_moved"; from: string; to: string }
  | { kind: "command"; command: string; exit_code: number | null }
  | { kind: "http_sent"; method: string; url: string; status: number }
  | { kind: "opened"; target: string }
  | { kind: "mcp"; server: string; tool: string }
  | { kind: "screen"; app: string; action: string };

export interface Action {
  id: string;
  conversation_id: string;
  run_id: string;
  tool_use_id: string;
  tool: string;
  label: string;
  input: Record<string, unknown>;
  risk: "safe" | "sensitive" | "critical";
  decision: "auto" | "approved" | "approved_task" | "denied" | "blocked";
  status: "running" | "ok" | "error" | "denied" | "cancelled";
  output: string;
  effects: Effect[];
  duration_ms: number;
  created_at: string;
}

export type Preview =
  | { kind: "none" }
  | { kind: "diff"; path: string; diff: string; added: number; removed: number }
  | { kind: "command"; command: string; cwd: string }
  | { kind: "http"; method: string; url: string; body: string }
  | { kind: "text"; text: string };

export interface Approval {
  id: string;
  conversation_id: string;
  tool: string;
  label: string;
  risk: "safe" | "sensitive" | "critical";
  reason: string;
  preview: Preview;
  grantable: boolean;
}

export type Decision = { decision: "allow" } | { decision: "allow_for_task" } | { decision: "deny"; feedback: string };

export interface ProjectTask {
  id: number;
  title: string;
  status: "todo" | "doing" | "done";
}

export interface Detail {
  conversation: Conversation;
  messages: Message[];
  runs: Run[];
  actions: Action[];
  approvals: Approval[];
  running: boolean;
  tasks: ProjectTask[];
}

export interface Memory {
  id: string;
  kind: "preference" | "fact" | "project" | "correction" | "lesson" | "rule";
  content: string;
  workspace: string | null;
  created_at: string;
}

export type Phase = "thinking" | "writing" | "tool" | "approval";

export type AgentEvent =
  | { type: "run_started"; run: Run }
  | { type: "phase"; phase: Phase; detail: string }
  | { type: "text_delta"; text: string }
  | { type: "thinking_delta"; text: string }
  | { type: "stream_reset" }
  | { type: "message"; message: Message }
  | { type: "plan"; plan: Plan }
  | { type: "action"; action: Action }
  | { type: "action_output"; action_id: string; chunk: string }
  | { type: "approval_requested"; approval: Approval }
  | { type: "approval_resolved"; approval_id: string }
  | { type: "notice"; text: string }
  | { type: "workspace"; path: string }
  | { type: "run_finished"; run: Run }
  | { type: "learned"; proposals: number };

export interface Profile {
  id: string;
  name: string;
  avatar: string;
  color: string;
  specialty: string;
  description: string;
  personality: string;
  instructions: string;
  provider: string;
  model: string;
  tools: string[];
  policy: Policy;
  personal_memory: boolean;
  shared_memory: boolean;
  enabled: boolean;
  manager: boolean;
}

export interface Mission {
  id: string;
  title: string;
  objective: string;
  workspace: string | null;
  status: "running" | "completed" | "failed" | "cancelled" | "limit" | "interrupted";
  result: string;
  limits: TeamLimits;
  members: Profile[];
  input_tokens: number;
  output_tokens: number;
  created_at: string;
  finished_at: string | null;
}

export interface Task {
  mission_id: string;
  id: string;
  title: string;
  description: string;
  agent_id: string;
  created_by: string;
  status: "pending" | "running" | "done" | "failed" | "cancelled" | "interrupted";
  depends_on: string[];
  result: string;
  attempts: number;
  started_at: string | null;
  finished_at: string | null;
}

export interface TeamMessage {
  id: number;
  mission_id: string;
  sender: string;
  recipient: string;
  kind: "message" | "help" | "result" | "handoff" | "notification";
  content: string;
  task_id: string | null;
  created_at: string;
}

/** Proposition de MOCHI : sans effet tant qu'elle n'est pas acceptée. */
export interface Proposal {
  id: string;
  kind: "lesson" | "rule";
  content: string;
  reason: string;
  origin: string;
  workspace: string | null;
  created_at: string;
}

export interface Review {
  id: string;
  source: "run" | "mission";
  title: string;
  outcome: string;
  went_well: string[];
  went_wrong: string[];
  tokens: number;
  created_at: string;
}

export interface StudiedDocument {
  id: string;
  title: string;
  source: string;
  created_at: string;
}

export interface BrainModel {
  path: string;
  manifest: { name: string; version: string; runtime: string; context_length: number; tools: boolean; images: boolean; license: string } | null;
  /** Empêchent le chargement. */
  problems: string[];
  warnings: string[];
  missing: string[];
  size: number;
}

export interface BrainStatus {
  state: "absent" | "unloaded" | "loading" | "ready" | "failed";
  error: string | null;
  inference_error: string | null;
  loaded: string | null;
  active_requests: number;
  /** Le modèle lit d'avance les consignes de MOCHI. */
  preparing: boolean;
  runtimes: string[];
  models: BrainModel[];
  /** Chemin du modèle choisi. */
  active: string;
}

export interface Learning {
  proposals: Proposal[];
  reviews: Review[];
  documents: StudiedDocument[];
}

export interface TeamMemory {
  id: string;
  agent_id: string | null;
  author: string;
  workspace: string | null;
  content: string;
  created_at: string;
}

export interface ArtifactInfo {
  mission_id: string;
  name: string;
  version: number;
  kind: "report" | "note" | "code" | "design";
  author: string;
  size: number;
  created_at: string;
}

export interface FileVersion {
  mission_id: string;
  path: string;
  version: number;
  author: string;
  exists: boolean;
  created_at: string;
}

export type MemberStatus = "idle" | "queued" | "working" | "waiting" | "error";

export interface TeamOverview {
  agents: Profile[];
  missions: Mission[];
  running: string[];
  avatars: string[];
  tools: string[];
}

export interface MissionView {
  mission: Mission;
  running: boolean;
  tasks: Task[];
  messages: TeamMessage[];
  artifacts: ArtifactInfo[];
  files: FileVersion[];
  actions: Action[];
  approvals: Approval[];
  statuses: Record<string, [MemberStatus, string]>;
}

export type TeamEvent =
  | { type: "team_mission"; mission: Mission }
  | { type: "team_task"; task: Task }
  | { type: "team_message"; message: TeamMessage }
  | { type: "team_member"; agent_id: string; status: MemberStatus; detail: string }
  | { type: "team_artifact"; artifact: ArtifactInfo }
  | { type: "team_file"; file: FileVersion };

/** `conversation_id` désigne une conversation, une mission, ou `mission:agent` pour le travail d'un agent. */
export interface Envelope {
  conversation_id: string;
  event: AgentEvent | TeamEvent;
}
