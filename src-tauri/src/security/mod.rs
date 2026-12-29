//! Tout ce qui limite l'agent : chemins, secrets, confirmations, processus, réseau.

pub mod approval;
pub mod net;
pub mod paths;
pub mod process;
pub mod screen;
pub mod secrets;

use crate::config::PluginPolicy;
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Risk {
    /// Lecture dans le dossier de travail, plan, recherche web.
    Safe,
    /// Modifie des fichiers, exécute du code ou envoie des données.
    Sensitive,
    /// Demande toujours une confirmation, quels que soient les réglages.
    Critical,
}

/// Faut-il demander à l'utilisateur ? `granted` : autorisation déjà donnée pour cette tâche.
pub fn needs_approval(risk: Risk, policy: PluginPolicy, granted: bool) -> bool {
    match (risk, policy) {
        (Risk::Critical, _) => true,
        _ if granted => false,
        (_, PluginPolicy::Strict) => true,
        (Risk::Sensitive, PluginPolicy::Standard) => true,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matrice_des_confirmations() {
        use PluginPolicy::*;
        use Risk::*;
        assert!(!needs_approval(Safe, Standard, false));
        assert!(needs_approval(Safe, Strict, false));
        assert!(needs_approval(Sensitive, Standard, false));
        assert!(!needs_approval(Sensitive, Standard, true));
        assert!(!needs_approval(Sensitive, Auto, false));
        // Ni le mode automatique ni une autorisation antérieure ne couvrent une action critique.
        assert!(needs_approval(Critical, Auto, true));
    }
}
