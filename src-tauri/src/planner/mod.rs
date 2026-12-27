//! Plan de la tâche en cours : étapes, priorités et avancement.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepStatus {
    Pending,
    InProgress,
    Done,
    Failed,
    Skipped,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Priority {
    High,
    #[default]
    Normal,
    Low,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlanStep {
    pub title: String,
    pub status: StepStatus,
    #[serde(default)]
    pub priority: Priority,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Plan {
    pub objective: String,
    pub steps: Vec<PlanStep>,
}

impl Plan {
    pub fn validate(&self) -> Result<(), String> {
        if self.steps.is_empty() || self.steps.len() > 30 {
            return Err(tr!("Le plan doit contenir entre 1 et 30 étapes.", "The plan must contain between 1 and 30 steps.").into());
        }
        if self.steps.iter().any(|s| s.title.trim().is_empty()) {
            return Err(tr!("Chaque étape doit avoir un titre.", "Each step must have a title.").into());
        }
        if self.steps.iter().filter(|s| s.status == StepStatus::InProgress).count() > 1 {
            return Err(tr!("Une seule étape peut être in_progress à la fois.", "Only one step can be in_progress at a time.").into());
        }
        Ok(())
    }

    pub fn open_steps(&self) -> Vec<&str> {
        self.steps
            .iter()
            .filter(|s| matches!(s.status, StepStatus::Pending | StepStatus::InProgress))
            .map(|s| s.title.as_str())
            .collect()
    }

    pub fn progress(&self) -> String {
        let closed = self.steps.len() - self.open_steps().len();
        trf!("{closed}/{} étapes terminées", "{closed}/{} steps completed", self.steps.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suit_les_etapes_ouvertes() {
        let plan: Plan = serde_json::from_value(serde_json::json!({
            "objective": "x",
            "steps": [
                {"title": "a", "status": "done"},
                {"title": "b", "status": "in_progress", "priority": "high"},
                {"title": "c", "status": "pending"}
            ]
        }))
        .unwrap();
        assert!(plan.validate().is_ok());
        assert_eq!(plan.open_steps(), ["b", "c"]);
        assert_eq!(plan.progress(), "1/3 étapes terminées");
    }

    #[test]
    fn refuse_deux_etapes_actives() {
        let step = PlanStep { title: "a".into(), status: StepStatus::InProgress, priority: Priority::Normal, note: None };
        assert!(Plan { objective: String::new(), steps: vec![step.clone(), step] }.validate().is_err());
    }
}
