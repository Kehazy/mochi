//! Bilan d'un travail terminé : ce qui a marché, ce qui a échoué, et ce qu'il faut en retenir.

use super::Review;
use crate::{
    agent::Agent,
    config::{PluginPolicy, Settings},
    error::{AppError, Result},
    events::AgentEvent,
    memory::{new_id, now, ActionRow},
    providers::{Block, ChatRequest, Message, Role},
    security::secrets::redact,
    tools::{short, truncate_middle},
};
use serde::Deserialize;
use std::{fmt::Write as _, sync::Arc, time::Duration};

/// Au-delà, une tâche mérite un bilan même si tout s'est bien passé.
const MANY_ACTIONS: usize = 8;
const MAX_WAIT: Duration = Duration::from_secs(180);

/// Travail terminé, tel que l'application l'a enregistré.
pub(crate) struct Work {
    /// `run` ou `mission`.
    pub source: &'static str,
    pub source_id: String,
    pub title: String,
    pub request: String,
    pub outcome: String,
    pub report: String,
    pub workspace: Option<String>,
    pub actions: Vec<ActionRow>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Answer {
    went_well: Vec<String>,
    went_wrong: Vec<String>,
    lessons: Vec<Lesson>,
    improvement: Option<Improvement>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Lesson {
    problem: String,
    solution: String,
    project: bool,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Improvement {
    reason: String,
    rule: String,
}

fn prompt() -> &'static str {
    tr!(include_str!("../../../config/review-prompt.md"), include_str!("../../../config/review-prompt.en.md"))
}

/// Lit la réponse même entourée de texte ou d'un bloc de code.
fn parse(text: &str) -> Option<Answer> {
    let (start, end) = (text.find('{')?, text.rfind('}')?);
    serde_json::from_str(text.get(start..=end)?).ok()
}

fn sentences(list: Vec<String>) -> Vec<String> {
    list.iter().map(|s| s.trim()).filter(|s| !s.is_empty()).take(3).map(|s| s.chars().take(400).collect()).collect()
}

impl Work {
    fn problems(&self) -> usize {
        self.actions.iter().filter(|a| matches!(a.status.as_str(), "error" | "denied")).count()
    }

    /// Un bilan coûte une requête : seulement s'il y a quelque chose à apprendre.
    fn worth_it(&self) -> bool {
        match self.source {
            "mission" => self.outcome != "cancelled",
            _ => self.outcome != "cancelled" && !self.actions.is_empty() && (self.outcome != "completed" || self.problems() > 0 || self.actions.len() >= MANY_ACTIONS),
        }
    }

    fn describe(&self, known: &[String]) -> String {
        let mut out = trf!(
            "Demande :\n{}\n\nÉtat final : {}\n\nCompte rendu :\n{}\n\nActions, dans l'ordre :\n", "Request:\n{}\n\nFinal state: {}\n\nReport:\n{}\n\nActions, in order:\n",
            truncate_middle(&self.request, 3000),
            self.outcome,
            truncate_middle(&self.report, 4000)
        );
        // Les échecs sont détaillés ; ce qui a marché tient en une ligne.
        let first = self.actions.len().saturating_sub(80);
        for a in &self.actions[first..] {
            let _ = write!(out, "- [{}] {}", a.status, short(&a.label, 120));
            if matches!(a.status.as_str(), "error" | "denied") {
                let _ = write!(out, " → {}", truncate_middle(&a.output, 400).replace('\n', " "));
            }
            out.push('\n');
        }
        if !known.is_empty() {
            out += tr!("\nDéjà retenu, à ne pas proposer de nouveau :\n", "\nAlready remembered, do not suggest again:\n");
            for k in known {
                let _ = writeln!(out, "- {k}");
            }
        }
        out
    }
}

impl Agent {
    /// Fait le bilan en arrière-plan. Un échec est sans conséquence sur le travail, déjà terminé.
    pub(crate) fn review(self: &Arc<Self>, settings: Settings, work: Work) {
        if !settings.self_review || !settings.memory_enabled || !settings.plugin("memory").enabled || !work.worth_it() {
            return;
        }
        let agent = self.clone();
        tokio::spawn(async move {
            let id = work.source_id.clone();
            if let Ok(Ok(proposals)) = tokio::time::timeout(MAX_WAIT, agent.reflect(&settings, work)).await {
                agent.exec.emit(&id, AgentEvent::Learned { proposals });
            }
        });
    }

    async fn reflect(&self, settings: &Settings, work: Work) -> Result<usize> {
        let store = &self.exec.store;
        let known: Vec<String> = store.memories("")?.into_iter().filter(|m| matches!(m.kind.as_str(), "lesson" | "rule" | "correction")).take(40).map(|m| m.content).collect();
        let secrets = self.exec.known_secrets(settings);
        let provider = self.provider(settings, &settings.provider).map_err(|e| AppError::msg(e.to_string()))?;
        let req = ChatRequest {
            model: settings.model(),
            system: prompt().into(),
            messages: vec![Message { role: Role::User, blocks: vec![Block::Text { text: redact(&work.describe(&known), &secrets) }] }],
            tools: vec![],
            effort: (settings.effort != "auto").then(|| settings.effort.clone()),
            num_ctx: settings.ollama_num_ctx,
        };
        let done = provider.stream(&req, &mut |_| {}).await.map_err(|e| AppError::msg(e.to_string()))?;
        let text: String = done.blocks.iter().filter_map(|b| if let Block::Text { text } = b { Some(text.as_str()) } else { None }).collect();
        let answer = parse(&redact(&text, &secrets)).ok_or_else(|| AppError::msg(tr!("Bilan illisible.", "Unreadable review.")))?;

        store.add_review(&Review {
            id: new_id(),
            source: work.source.into(),
            source_id: work.source_id.clone(),
            title: work.title.clone(),
            outcome: work.outcome.clone(),
            went_well: sentences(answer.went_well),
            went_wrong: sentences(answer.went_wrong),
            tokens: (done.usage.input_tokens + done.usage.output_tokens) as i64,
            created_at: now(),
        })?;

        // En automatique, l'utilisateur a choisi de laisser MOCHI mémoriser seul. Une consigne attend toujours son accord.
        let auto = settings.plugin("memory").policy == PluginPolicy::Auto;
        let mut waiting = 0;
        for l in answer.lessons.iter().filter(|l| !l.problem.trim().is_empty() && !l.solution.trim().is_empty()).take(3) {
            let content = trf!("{} Solution : {}", "{} Solution: {}", l.problem.trim(), l.solution.trim());
            let ws = work.workspace.as_deref().filter(|_| l.project);
            if let Ok(Some(p)) = store.propose("lesson", &content, "", &work.title, ws) {
                if auto {
                    store.decide(&p.id, true, None)?;
                } else {
                    waiting += 1;
                }
            }
        }
        if let Some(i) = answer.improvement.filter(|i| !i.rule.trim().is_empty()) {
            waiting += usize::from(matches!(store.propose("rule", &i.rule, &i.reason, &work.title, None), Ok(Some(_))));
        }
        Ok(waiting)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lit_une_reponse_entouree_de_texte() {
        let a = parse("Voici :\n```json\n{\"went_well\": [\"ok\"], \"lessons\": [{\"problem\": \"a\", \"solution\": \"b\"}], \"improvement\": null}\n```").unwrap();
        assert_eq!((a.went_well.len(), a.lessons.len(), a.lessons[0].project), (1, 1, false));
        assert!(a.improvement.is_none() && parse("rien").is_none() && parse("} {").is_none());
    }
}
