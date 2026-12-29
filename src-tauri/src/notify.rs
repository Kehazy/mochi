//! Choisit les évènements qui méritent une notification Windows. L'affichage est dans `lib.rs`.

use crate::events::{AgentEvent, Envelope};
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Notice {
    #[serde(skip)]
    pub title: String,
    /// Vide : le titre de la conversation le remplace.
    #[serde(skip)]
    pub body: String,
    /// Ce qu'un clic ouvre : une mission, sinon une conversation.
    pub mission: bool,
    pub id: String,
}

/// `None` si l'utilisateur n'a rien à savoir : travail en cours, ou arrêt qu'il a demandé.
pub fn notice(envelope: &Envelope) -> Option<Notice> {
    // La session d'un agent d'équipe s'appelle « mission:agent ».
    let (id, member) = envelope.conversation_id.split_once(':').map_or((envelope.conversation_id.as_str(), false), |(m, _)| (m, true));
    let make = |mission: bool, title: &str, body: &str| Some(Notice { title: title.into(), body: body.into(), mission, id: id.into() });
    match &envelope.event {
        AgentEvent::ApprovalRequested { approval } => make(member, tr!("MOCHI attend votre accord", "MOCHI needs your approval"), &approval.label),
        AgentEvent::RunFinished { run } => match run.status.as_str() {
            "completed" => make(false, tr!("Tâche terminée", "Task completed"), ""),
            "failed" => make(false, tr!("La tâche a échoué", "The task failed"), ""),
            "limit" => make(false, tr!("Tâche en pause : limite d'étapes atteinte", "Task paused: step limit reached"), ""),
            _ => None,
        },
        AgentEvent::TeamMission { mission } => match mission.status.as_str() {
            "completed" => make(true, tr!("Mission terminée", "Mission completed"), &mission.title),
            "failed" => make(true, tr!("La mission a échoué", "The mission failed"), &mission.title),
            "limit" => make(true, tr!("Mission arrêtée : limite atteinte", "Mission stopped: limit reached"), &mission.title),
            _ => None,
        },
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        config::TeamLimits,
        memory::RunRow,
        providers::Usage,
        security::{
            approval::{PendingApproval, Preview},
            Risk,
        },
        team::Mission,
    };

    fn from(id: &str, event: AgentEvent) -> Option<(String, String, bool, String)> {
        notice(&Envelope { conversation_id: id.into(), event }).map(|n| (n.title, n.body, n.mission, n.id))
    }

    fn approval(id: &str) -> AgentEvent {
        AgentEvent::ApprovalRequested {
            approval: PendingApproval {
                id: "a".into(),
                conversation_id: id.into(),
                tool: "write_file".into(),
                label: "Écrire a.txt".into(),
                risk: Risk::Sensitive,
                reason: String::new(),
                preview: Preview::None,
                grantable: true,
            },
        }
    }

    fn run(status: &str) -> AgentEvent {
        AgentEvent::RunFinished {
            run: RunRow { id: "r".into(), conversation_id: "c".into(), status: status.into(), error: None, usage: Usage::default(), started_at: String::new(), finished_at: None },
        }
    }

    fn mission(status: &str) -> AgentEvent {
        AgentEvent::TeamMission {
            mission: Mission {
                id: "m".into(),
                title: "Horloge".into(),
                objective: String::new(),
                workspace: None,
                status: status.into(),
                result: String::new(),
                limits: TeamLimits::default(),
                members: vec![],
                usage: Usage::default(),
                created_at: String::new(),
                finished_at: None,
            },
        }
    }

    #[test]
    fn un_accord_ouvre_la_conversation_ou_la_mission() {
        let title = "MOCHI attend votre accord".to_string();
        assert_eq!(from("c", approval("c")), Some((title.clone(), "Écrire a.txt".into(), false, "c".into())));
        assert_eq!(from("m:developer", approval("m:developer")), Some((title, "Écrire a.txt".into(), true, "m".into())));
    }

    #[test]
    fn seule_une_fin_non_demandee_est_signalee() {
        assert_eq!(from("c", run("completed")), Some(("Tâche terminée".into(), String::new(), false, "c".into())));
        assert_eq!(from("m", mission("completed")), Some(("Mission terminée".into(), "Horloge".into(), true, "m".into())));
        for status in ["failed", "limit"] {
            assert!(from("c", run(status)).is_some() && from("m", mission(status)).is_some(), "{status}");
        }
        // Envoyé à chaque réponse d'un modèle, ou arrêté par l'utilisateur.
        assert!(from("m", mission("running")).is_none());
        assert!(from("c", run("cancelled")).is_none() && from("m", mission("cancelled")).is_none());
        assert!(from("c", AgentEvent::StreamReset).is_none());
    }
}
