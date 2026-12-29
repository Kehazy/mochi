//! Accès de Mochi Brain à la mémoire de MOCHI. Il n'y en a qu'une : ce module n'enregistre rien ailleurs.
//!
//! Les souvenirs utiles sont déjà joints à chaque demande, pour tous les fournisseurs. Cette interface sert à un
//! moteur qui voudrait en chercher d'autres, ou préparer un entraînement.

use crate::{
    memory::{Memory, Store},
    team::Recalled,
};

pub trait BrainMemory: Send + Sync {
    /// Préférences, faits, corrections et consignes, généraux ou propres au dossier ouvert.
    fn remembered(&self, workspace: Option<&str>) -> Result<Vec<Memory>, String>;
    /// Leçons et passages de documents proches d'un sujet.
    fn search(&self, workspace: Option<&str>, query: &str, limit: usize) -> Result<Vec<Recalled>, String>;
    /// Missions et tâches passées proches d'un sujet, réussies ou non.
    fn experiences(&self, workspace: Option<&str>, query: &str, limit: usize) -> Result<Vec<Recalled>, String>;
    /// Ce que l'utilisateur a écrit ou accepté : corrections, leçons et consignes. Seule matière sûre pour un entraînement.
    fn validated(&self) -> Result<Vec<Memory>, String>;
    /// Propose une leçon. Elle ne sert qu'une fois acceptée dans la page Apprentissage. `false` : déjà connue ou refusée.
    fn suggest(&self, content: &str, reason: &str) -> Result<bool, String>;
}

impl Store {
    /// L'utilisateur peut couper la mémoire : le modèle n'y a alors plus accès non plus.
    fn memory_on(&self) -> Result<bool, String> {
        let s = self.settings().map_err(|e| e.to_string())?;
        Ok(s.memory_enabled && s.plugin("memory").enabled)
    }
}

impl BrainMemory for Store {
    fn remembered(&self, workspace: Option<&str>) -> Result<Vec<Memory>, String> {
        if !self.memory_on()? {
            return Ok(vec![]);
        }
        self.relevant_memories(workspace).map_err(|e| e.to_string())
    }

    fn search(&self, workspace: Option<&str>, query: &str, limit: usize) -> Result<Vec<Recalled>, String> {
        if !self.memory_on()? {
            return Ok(vec![]);
        }
        let mut found = self.recall_learned(workspace, query, limit, limit as u32).map_err(|e| e.to_string())?;
        found.truncate(limit);
        Ok(found)
    }

    fn experiences(&self, workspace: Option<&str>, query: &str, limit: usize) -> Result<Vec<Recalled>, String> {
        if !self.memory_on()? {
            return Ok(vec![]);
        }
        self.recall_team(None, true, workspace, query, "", limit).map_err(|e| e.to_string())
    }

    fn validated(&self) -> Result<Vec<Memory>, String> {
        if !self.memory_on()? {
            return Ok(vec![]);
        }
        let all = self.memories("").map_err(|e| e.to_string())?;
        Ok(all.into_iter().filter(|m| matches!(m.kind.as_str(), "correction" | "lesson" | "rule")).collect())
    }

    fn suggest(&self, content: &str, reason: &str) -> Result<bool, String> {
        if !self.memory_on()? {
            return Ok(false);
        }
        self.propose("lesson", content, reason, "Mochi Brain", None).map(|p| p.is_some()).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn une_seule_memoire_et_rien_sans_accord() {
        let store = Store::in_memory().unwrap();
        let brain: &dyn BrainMemory = &store;
        store.add_memory("correction", "Vouvoyer les clients.", None).unwrap();
        store.add_document("guide.txt", "g", "Le tarif horaire est affiché à l'accueil.").unwrap();
        assert_eq!(brain.remembered(None).unwrap().len(), 1);
        assert!(brain.search(None, "tarif", 3).unwrap()[0].text.contains("accueil"));

        assert!(brain.suggest("Relire avant d'envoyer.", "une faute").unwrap());
        assert_eq!(brain.validated().unwrap().len(), 1, "une suggestion n'est pas validée");
        store.decide(&store.proposals().unwrap()[0].id, true, None).unwrap();
        assert_eq!(brain.validated().unwrap().len(), 2);

        // Mémoire coupée par l'utilisateur.
        let mut s = store.settings().unwrap();
        s.memory_enabled = false;
        store.save_settings(&s).unwrap();
        assert!(brain.remembered(None).unwrap().is_empty() && brain.search(None, "tarif", 3).unwrap().is_empty() && brain.validated().unwrap().is_empty());
        assert!(!brain.suggest("Autre idée.", "").unwrap());
    }
}
