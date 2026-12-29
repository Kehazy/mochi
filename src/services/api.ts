import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type {
  Action, ArtifactInfo, Bootstrap, BrainStatus, Conversation, Decision, Detail, Envelope, FileVersion, Learning, McpTool, Memory, Mission, MissionView, Picture, Profile, Run,
  Settings, Task, TeamLimits, TeamMemory, TeamOverview, UpdateInfo,
} from "./types";

export const api = {
  bootstrap: () => invoke<Bootstrap>("bootstrap"),
  saveSettings: (settings: Settings) => invoke<Bootstrap>("save_settings", { settings }),
  setSecret: (name: string, value: string) => invoke<Bootstrap>("set_secret", { name, value }),
  checkUpdate: () => invoke<UpdateInfo | null>("check_update"),
  installUpdate: () => invoke<void>("install_update"),
  onUpdateProgress: (handler: (p: { received: number; total: number | null }) => void) => listen<{ received: number; total: number | null }>("update", (e) => handler(e.payload)),
  addKey: (value: string) => invoke<Bootstrap>("add_key", { value }),
  testMcp: (id: string) => invoke<McpTool[]>("test_mcp", { id }),
  listModels: (provider: string) => invoke<{ id: string; name: string }[]>("list_models", { provider }),

  conversations: (query: string) => invoke<Conversation[]>("list_conversations", { query }),
  open: (id: string) => invoke<Detail>("open_conversation", { id }),
  create: (workspace: string | null) => invoke<Conversation>("create_conversation", { workspace }),
  rename: (id: string, title: string) => invoke<void>("rename_conversation", { id, title }),
  remove: (id: string) => invoke<void>("delete_conversation", { id }),
  pickFolder: () => invoke<string | null>("pick_folder"),
  setWorkspace: (id: string, path: string | null) => invoke<string | null>("set_workspace", { id, path }),

  send: (id: string, text: string, images: Picture[]) => invoke<Run>("send_message", { id, text, images }),
  stop: (id: string) => invoke<boolean>("stop_run", { id }),
  resolve: (id: string, decision: Decision) => invoke<boolean>("resolve_approval", { id, decision }),

  memories: (query: string) => invoke<Memory[]>("list_memories", { query }),
  addMemory: (kind: string, content: string) => invoke<Memory>("add_memory", { kind, content }),
  updateMemory: (id: string, content: string) => invoke<void>("update_memory", { id, content }),
  brainStatus: () => invoke<BrainStatus>("brain_status"),
  /** Ouvre le choix de dossier. */
  brainAdd: () => invoke<boolean>("brain_add"),
  brainSelect: (path: string) => invoke<void>("brain_select", { path }),
  brainForget: (path: string) => invoke<void>("brain_forget", { path }),
  brainLoad: () => invoke<void>("brain_load"),
  brainUnload: () => invoke<void>("brain_unload"),
  learning: () => invoke<Learning>("learning"),
  decideProposal: (id: string, accept: boolean, content: string) => invoke<void>("decide_proposal", { id, accept, content }),
  deleteReview: (id: string) => invoke<void>("delete_review", { id }),
  /** Ouvre le choix de fichiers. Renvoie la raison de chaque échec. */
  pickDocuments: () => invoke<string[]>("pick_documents"),
  deleteDocument: (id: string) => invoke<void>("delete_document", { id }),
  deleteMemory: (id: string) => invoke<boolean>("delete_memory", { id }),

  team: () => invoke<TeamOverview>("team_overview"),
  saveAgent: (profile: Profile) => invoke<Profile>("save_agent", { profile }),
  duplicateAgent: (id: string) => invoke<Profile>("duplicate_agent", { id }),
  deleteAgent: (id: string) => invoke<void>("delete_agent", { id }),
  agentHistory: (id: string | null) => invoke<{ memories: TeamMemory[]; tasks: Task[] }>("agent_history", { id }),
  addTeamMemory: (agentId: string | null, content: string) => invoke<TeamMemory>("add_team_memory", { agentId, content }),
  deleteTeamMemory: (id: string) => invoke<void>("delete_team_memory", { id }),
  mission: (id: string) => invoke<MissionView>("open_mission", { id }),
  startMission: (objective: string, workspace: string | null, limits: TeamLimits) =>
    invoke<Mission>("start_mission", { objective, workspace, limits }),
  resumeMission: (id: string) => invoke<Mission>("resume_mission", { id }),
  stopMission: (id: string) => invoke<boolean>("stop_mission", { id }),
  stopEverything: () => invoke<number>("stop_everything"),
  deleteMission: (id: string) => invoke<void>("delete_mission", { id }),
  say: (missionId: string, agentId: string, text: string) => invoke<void>("say_to_agent", { missionId, agentId, text }),
  artifact: (missionId: string, name: string, version: number | null) =>
    invoke<ArtifactInfo & { content: string }>("read_artifact", { missionId, name, version }),
  fileVersion: (missionId: string, path: string, version: number) =>
    invoke<string | null>("read_file_version", { missionId, path, version }),
  restoreFile: (missionId: string, path: string, version: number) =>
    invoke<FileVersion>("restore_file_version", { missionId, path, version }),

  actions: () => invoke<Action[]>("list_actions"),
  openLink: (url: string) => invoke<void>("open_link", { url }),
  /** Clic sur une notification Windows. */
  onOpen: (handler: (target: { mission: boolean; id: string }) => void) => listen<{ mission: boolean; id: string }>("open", (e) => handler(e.payload)),
  onEvent: (handler: (e: Envelope) => void) => listen<Envelope>("agent", (e) => handler(e.payload)),
};
