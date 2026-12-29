//! Événements temps réel envoyés à l'interface pendant une tâche.

use crate::{
    memory::{ActionRow, MessageRow, RunRow},
    planner::Plan,
    security::approval::PendingApproval,
    team::{ArtifactInfo, FileVersion, MemberStatus, Mission, Task, TeamMessage},
};
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AgentEvent {
    RunStarted { run: RunRow },
    /// Phase en cours : `thinking`, `writing`, `tool` ou `approval`.
    Phase { phase: &'static str, detail: String },
    TextDelta { text: String },
    ThinkingDelta { text: String },
    /// Le flux a été interrompu et la requête repart : effacer le texte partiel.
    StreamReset,
    Message { message: MessageRow },
    Plan { plan: Plan },
    Action { action: ActionRow },
    ActionOutput { action_id: String, chunk: String },
    ApprovalRequested { approval: PendingApproval },
    ApprovalResolved { approval_id: String },
    Notice { text: String },
    Workspace { path: String },
    RunFinished { run: RunRow },
    /// Un bilan vient d'être fait. `proposals` : nombre de propositions à valider.
    Learned { proposals: usize },
    TeamMission { mission: Mission },
    TeamTask { task: Task },
    TeamMessage { message: TeamMessage },
    TeamMember { agent_id: String, status: MemberStatus, detail: String },
    TeamArtifact { artifact: ArtifactInfo },
    TeamFile { file: FileVersion },
}

#[derive(Debug, Clone, Serialize)]
pub struct Envelope {
    pub conversation_id: String,
    pub event: AgentEvent,
}

pub trait EventSink: Send + Sync {
    fn emit(&self, envelope: Envelope);
}
