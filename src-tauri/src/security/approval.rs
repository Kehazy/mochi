//! Demandes de confirmation en attente d'une réponse de l'utilisateur.

use super::Risk;
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, sync::Mutex};
use tokio::sync::oneshot;

/// Détail exact de ce qui sera exécuté, affiché dans la demande.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Preview {
    None,
    Diff { path: String, diff: String, added: usize, removed: usize },
    Command { command: String, cwd: String },
    Http { method: String, url: String, body: String },
    Text { text: String },
}

#[derive(Debug, Clone, Serialize)]
pub struct PendingApproval {
    pub id: String,
    pub conversation_id: String,
    pub tool: String,
    pub label: String,
    pub risk: Risk,
    pub reason: String,
    pub preview: Preview,
    /// L'autorisation peut couvrir les actions semblables jusqu'à la fin de la tâche.
    pub grantable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "decision", rename_all = "snake_case")]
pub enum Decision {
    Allow,
    AllowForTask,
    Deny {
        #[serde(default)]
        feedback: String,
    },
}

#[derive(Default)]
pub struct Approvals {
    pending: Mutex<HashMap<String, (PendingApproval, oneshot::Sender<Decision>)>>,
}

impl Approvals {
    pub fn register(&self, approval: PendingApproval) -> oneshot::Receiver<Decision> {
        let (tx, rx) = oneshot::channel();
        self.pending.lock().unwrap().insert(approval.id.clone(), (approval, tx));
        rx
    }

    /// `false` si la demande n'existe plus (déjà traitée ou tâche arrêtée).
    pub fn resolve(&self, id: &str, decision: Decision) -> bool {
        let entry = self.pending.lock().unwrap().remove(id);
        entry.is_some_and(|(_, tx)| tx.send(decision).is_ok())
    }

    pub fn discard(&self, id: &str) {
        self.pending.lock().unwrap().remove(id);
    }

    pub fn for_conversation(&self, conversation_id: &str) -> Vec<PendingApproval> {
        let map = self.pending.lock().unwrap();
        map.values().filter(|(a, _)| a.conversation_id == conversation_id).map(|(a, _)| a.clone()).collect()
    }
}
