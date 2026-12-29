//! Équipe d'agents : chaque agent est une tâche Tokio avec sa boîte de réception, son modèle et son
//! historique. Les modèles décident du travail ; le moteur gère dépendances, parallélisme et limites.

mod files;
mod mission;
pub mod profile;
mod store;
mod tools;

pub use mission::Team;
pub use profile::Profile;
pub(crate) use store::words;
pub use store::{Artifact, ArtifactInfo, FileVersion, Mission, Recalled, Task, TeamMemory, TeamMessage};

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MemberStatus {
    Idle,
    /// En file d'attente : le nombre maximal d'agents simultanés est atteint.
    Queued,
    Working,
    /// Attend la réponse d'un collègue.
    Waiting,
    Error,
}

/// Session privée d'un agent dans une mission. Sert d'identifiant de conversation et de journal.
pub fn session_id(mission_id: &str, agent_id: &str) -> String {
    format!("{mission_id}:{agent_id}")
}
